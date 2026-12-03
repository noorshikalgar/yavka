// The live connection: every check result and activity line as it happens,
// over one Server-Sent Events stream. Reconnects on its own.
import { SvelteMap } from 'svelte/reactivity';
import { fetchEvents, fetchStatus, type HealthEvent, type Status, type StatusList } from './health.ts';
import { fetchHost, type HostStats } from './host.ts';
import { fetchWidgets, type WidgetState } from './widgets.ts';

export type Connection = 'connecting' | 'live' | 'reconnecting';

/** What the page loader already read, so the first paint shows it (no jump when it arrives). */
export type LiveSeed = { status: StatusList | null; events: HealthEvent[] | null; widgets: WidgetState[] | null };

export class Live {
	statuses = new SvelteMap<string, Status>();
	/** Numbers from the apps' own APIs, by service id. */
	widgets = new SvelteMap<string, WidgetState>();
	events = $state<HealthEvent[]>([]);
	connection = $state<Connection>('connecting');
	/** The machine's CPU, memory, disks and network; null until the first sample. */
	host = $state<HostStats | null>(null);
	/** When the live stream dropped (seconds since 1970), while it is down. */
	downSince = $state<number | null>(null);
	/** Why the health status could not be read, while it cannot. */
	statusError = $state<string | null>(null);
	/** Why the host stats could not be read, when there are none to show. */
	hostError = $state<string | null>(null);
	/** Seconds since 1970, ticking, for "4 min ago". */
	now = $state(Date.now() / 1000);
	/** Called when the config changed or the session ended. */
	private hooks: { dashboard?: () => void; signout?: () => void } = {};
	private es: EventSource | null = null;
	private timer: ReturnType<typeof setInterval> | undefined;
	private skew = 0;
	private retry: ReturnType<typeof setTimeout> | undefined;

	/** Fill in what the page loader read. Call before the first render. */
	seed(s: LiveSeed) {
		if (s.status) this.putStatuses(s.status);
		if (s.events) this.events = s.events;
		if (s.widgets) this.putWidgets(s.widgets);
	}

	private putStatuses(s: StatusList) {
		// Use the server's clock for "ago", in case this device's clock is off.
		this.skew = s.now - Date.now() / 1000;
		this.now = s.now;
		const ids = new Set(s.services.map((x) => x.id));
		for (const id of [...this.statuses.keys()]) if (!ids.has(id)) this.statuses.delete(id);
		for (const x of s.services) this.statuses.set(x.id, x);
	}

	private putWidgets(list: WidgetState[]) {
		const ids = new Set(list.map((x) => x.id));
		for (const id of [...this.widgets.keys()]) if (!ids.has(id)) this.widgets.delete(id);
		for (const x of list) this.widgets.set(x.id, x);
	}

	start(hooks: { dashboard?: () => void; signout?: () => void }) {
		this.hooks = hooks;
		this.timer = setInterval(() => (this.now = Date.now() / 1000 + this.skew), 5000);
		this.open();
		void this.refresh();
	}

	stop() {
		this.es?.close();
		this.es = null;
		clearInterval(this.timer);
		clearTimeout(this.retry);
	}

	/** Everything again, e.g. after a reconnect. */
	async refresh() {
		clearTimeout(this.retry);
		const host = fetchHost().then(
			(h) => {
				this.host = h;
				this.hostError = null;
			},
			(e) => {
				if (!this.host) this.hostError = e instanceof Error ? e.message : 'The host stats could not be read.';
			}
		);
		const widgets = fetchWidgets().then(
			(w) => this.putWidgets(w.widgets),
			() => {
				/* tiles keep the numbers they have */
			}
		);
		try {
			const [s, e] = await Promise.all([fetchStatus(), fetchEvents(100)]);
			this.statusError = null;
			this.putStatuses(s);
			this.events = e.events;
		} catch (e) {
			// Tiles keep what they show; try again soon.
			this.statusError = e instanceof Error ? e.message : 'The health status could not be read.';
			this.retry = setTimeout(() => void this.refresh(), 15_000);
		}
		await Promise.all([host, widgets]);
	}

	put(s: Status) {
		this.statuses.set(s.id, s);
	}

	private open() {
		this.es?.close();
		const es = new EventSource('/api/stream');
		this.es = es;
		es.addEventListener('hello', () => {
			const wasDown = this.connection === 'reconnecting';
			this.connection = 'live';
			this.downSince = null;
			if (wasDown) void this.refresh();
		});
		es.addEventListener('status', (m) => this.put(JSON.parse((m as MessageEvent).data)));
		es.addEventListener('event', (m) => {
			const ev: HealthEvent = JSON.parse((m as MessageEvent).data);
			if (!this.events.some((e) => e.id === ev.id)) this.events = [ev, ...this.events].slice(0, 100);
		});
		es.addEventListener('dashboard', () => {
			this.hooks.dashboard?.();
			void this.refresh();
		});
		es.addEventListener('host', (m) => (this.host = JSON.parse((m as MessageEvent).data)));
		es.addEventListener('widget', (m) => {
			const w: WidgetState = JSON.parse((m as MessageEvent).data);
			this.widgets.set(w.id, w);
		});
		es.addEventListener('resync', () => void this.refresh());
		es.addEventListener('signout', () => {
			this.stop();
			this.hooks.signout?.();
		});
		es.onerror = () => {
			// EventSource retries by itself; say so in the header meanwhile.
			if (this.es !== es) return;
			if (this.connection !== 'reconnecting') this.downSince = Date.now() / 1000 + this.skew;
			this.connection = 'reconnecting';
		};
	}
}
