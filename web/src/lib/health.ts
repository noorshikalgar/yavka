// Health as the server reports it, and the words and shapes the page uses for it.
import { getJson, postJson } from './api.ts';
import type { Group, Service } from './dashboard.ts';

export type State = 'pending' | 'up' | 'slow' | 'down';
export type Bucket = { t: number; ms: number | null; ok: number; fail: number };
export type Status = {
	id: string;
	state: State;
	since: number | null;
	checked_at: number | null;
	latency_ms: number | null;
	code: number | null;
	error: string | null;
	failures: number;
	baseline_ms: number | null;
	uptime_24h: number | null;
	uptime_7d: number | null;
	last_ok_at: number | null;
	target: string;
	interval_s: number;
	history: Bucket[];
};
export type HealthEvent = {
	id: number;
	at: number;
	service_id: string | null;
	kind: 'down' | 'up' | 'slow' | 'normal' | 'config' | string;
	title: string;
	detail: string | null;
};

export type StatusList = { services: Status[]; now: number };
export const fetchStatus = (fetcher?: typeof fetch) => getJson<StatusList>('/api/status', { fetcher });
export const fetchEvents = (limit = 30, fetcher?: typeof fetch) => getJson<{ events: HealthEvent[] }>(`/api/events?limit=${limit}`, { fetcher });
export const checkNow = (id: string) =>
	postJson<Status>(`/api/services/${id.split('/').map(encodeURIComponent).join('/')}/check`, {});

// ---------- words ----------

const WORDS = ['No', 'One', 'Two', 'Three', 'Four', 'Five', 'Six', 'Seven', 'Eight', 'Nine', 'Ten'];
/** "Two services" for 2, "12 services" for 12. */
export function countWords(n: number, one: string, many = `${one}s`): string {
	return `${n <= 10 ? WORDS[n] : n} ${n === 1 ? one : many}`;
}

/** "just now", "45 s ago", "4 min ago", "3 h ago", "2 days ago". */
export function ago(at: number | null | undefined, now: number): string {
	if (at == null) return 'never';
	const s = Math.max(0, Math.round(now - at));
	if (s < 10) return 'just now';
	if (s < 60) return `${s} s ago`;
	if (s < 3600) return `${Math.floor(s / 60)} min ago`;
	if (s < 86400) return `${Math.floor(s / 3600)} h ago`;
	const d = Math.floor(s / 86400);
	return d === 1 ? 'yesterday' : `${d} days ago`;
}

/** "42 s", "4 min 12 s", "2 h 5 min", "3 d 4 h". */
export function duration(seconds: number): string {
	const s = Math.max(0, Math.round(seconds));
	if (s < 60) return `${s} s`;
	if (s < 3600) return `${Math.floor(s / 60)} min${s % 60 ? ` ${s % 60} s` : ''}`;
	if (s < 86400) {
		const m = Math.floor((s % 3600) / 60);
		return `${Math.floor(s / 3600)} h${m ? ` ${m} min` : ''}`;
	}
	const h = Math.floor((s % 86400) / 3600);
	return `${Math.floor(s / 86400)} d${h ? ` ${h} h` : ''}`;
}

/** "14:02" today, "Tue 14:02" this week, else "2 Dec 14:02". */
export function clock(at: number, now: number): string {
	const d = new Date(at * 1000);
	const time = d.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', hour12: false });
	const today = new Date(now * 1000).toDateString() === d.toDateString();
	if (today) return time;
	if (now - at < 6 * 86400) return `${d.toLocaleDateString([], { weekday: 'short' })} ${time}`;
	return `${d.toLocaleDateString([], { day: 'numeric', month: 'short' })} ${time}`;
}

export const pct = (v: number | null | undefined) =>
	v == null ? '—' : v >= 99.995 ? '100%' : v >= 99 ? `${v.toFixed(2)}%` : `${v.toFixed(1)}%`;

// ---------- the lab as a whole ----------

export type Summary = {
	checked: number;
	up: number;
	slow: number;
	down: number;
	pending: number;
	medianMs: number | null;
	uptime7d: number | null;
	lastCheck: number | null;
};

export function summarize(statuses: Iterable<Status>): Summary {
	const s: Summary = { checked: 0, up: 0, slow: 0, down: 0, pending: 0, medianMs: null, uptime7d: null, lastCheck: null };
	const lat: number[] = [];
	const ups: number[] = [];
	for (const x of statuses) {
		s.checked++;
		s[x.state]++;
		if (x.state !== 'down' && x.latency_ms != null) lat.push(x.latency_ms);
		if (x.uptime_7d != null) ups.push(x.uptime_7d);
		if (x.checked_at != null) s.lastCheck = Math.max(s.lastCheck ?? 0, x.checked_at);
	}
	lat.sort((a, b) => a - b);
	if (lat.length) s.medianMs = lat[Math.floor(lat.length / 2)];
	if (ups.length) s.uptime7d = ups.reduce((a, b) => a + b, 0) / ups.length;
	return s;
}

export type Issue = { service: Service; status: Status };

/** Services that need a look: down first, then slow; longest first. */
export function issues(groups: Group[], statuses: Map<string, Status>): Issue[] {
	const out: Issue[] = [];
	for (const g of groups)
		for (const service of g.services) {
			const status = statuses.get(service.id);
			if (status && (status.state === 'down' || status.state === 'slow')) out.push({ service, status });
		}
	const rank = (i: Issue) => (i.status.state === 'down' ? 0 : 1);
	return out.sort((a, b) => rank(a) - rank(b) || (a.status.since ?? 0) - (b.status.since ?? 0));
}

/** Most of the lab down at once: the cause is probably shared. */
export const MASS_OUTAGE = 0.8;
export const isMassOutage = (s: Summary) => s.down >= 3 && s.down >= MASS_OUTAGE * (s.checked - s.pending);

/** A chip above the tiles: one service, a whole group that is down, or "+N more". */
export type Chip =
	| { kind: 'service'; issue: Issue }
	| { kind: 'group'; group: Group; down: number; firstId: string }
	| { kind: 'more'; count: number };

/**
 * The chips to show for the issues, at most `max`. A group with every
 * checked service down becomes one chip; the rest fold into "+N more".
 */
export function chips(groups: Group[], all: Issue[], max = 4): Chip[] {
	const out: Chip[] = [];
	const folded = new Set<string>();
	for (const g of groups) {
		const checked = g.services.filter((s) => s.checked);
		const down = all.filter((i) => i.status.state === 'down' && g.services.some((s) => s.id === i.service.id));
		if (checked.length >= 2 && down.length === checked.length) {
			out.push({ kind: 'group', group: g, down: down.length, firstId: down[0].service.id });
			down.forEach((i) => folded.add(i.service.id));
		}
	}
	for (const issue of all) if (!folded.has(issue.service.id)) out.push({ kind: 'service', issue });
	if (out.length <= max) return out;
	const shown = out.slice(0, max - 1);
	const hidden = out.slice(max - 1).reduce((n, c) => n + (c.kind === 'group' ? c.down : 1), 0);
	return [...shown, { kind: 'more', count: hidden }];
}

/** The big line at the top of the dashboard. */
export function headline(s: Summary, issueCount: number): { text: string; accent: string | null; lede: string } {
	if (s.checked === 0) return { text: 'Nothing is checked yet', accent: null, lede: 'Services with a check show their health here.' };
	if (s.pending === s.checked) return { text: 'Checking your lab', accent: null, lede: `${countWords(s.checked, 'service')} being checked for the first time.` };
	if (isMassOutage(s)) {
		const all = s.down === s.checked - s.pending;
		return {
			text: all ? 'Nothing is ' : 'Most of the lab is ',
			accent: all ? 'answering' : 'not answering',
			lede: `${s.down} of ${s.checked - s.pending} services are down at once, so the cause is probably shared: the network, DNS, or the machine Yavka runs on.`
		};
	}
	if (issueCount === 0) {
		// Right after a start most checks are still running: say so, not "all quiet".
		if (s.pending) return { text: 'All quiet ', accent: 'so far', lede: `${s.up} of ${s.checked} answering; ${s.pending} still being checked.` };
		return { text: 'All quiet', accent: null, lede: `All ${s.checked} checked services are answering.` };
	}
	const verb = issueCount === 1 ? 'needs' : 'need';
	const rest = s.checked - issueCount - s.pending;
	return {
		text: `${countWords(issueCount, 'service')} ${verb} `,
		accent: 'a look',
		lede:
			rest > 0
				? `The other ${rest <= 10 ? WORDS[rest].toLowerCase() : rest} ${rest === 1 ? 'is' : 'are'} running normally.`
				: 'Nothing else is answering normally right now.'
	};
}

// ---------- sparkline ----------

export type Spark = { line: string; area: string; fails: { x: number; w: number }[] };

/** SVG paths for a 24-hour history in a `w` × `h` box. Gaps where there is no data. */
export function sparkline(history: Bucket[], w = 200, h = 30): Spark {
	const n = history.length;
	if (!n) return { line: '', area: '', fails: [] };
	const vals = history.map((b) => b.ms);
	// Some headroom, so the highest point does not touch the top edge.
	const max = Math.max(1, ...vals.filter((v): v is number => v != null)) * 1.25;
	const step = w / Math.max(1, n - 1);
	const y = (v: number) => (h - 3 - ((h - 6) * v) / max).toFixed(1);
	let line = '';
	let area = '';
	let run: string[] = [];
	const flush = () => {
		if (!run.length) return;
		// A lone point (e.g. the first half hour) is drawn as a short dash, so it shows.
		if (run.length === 1) {
			const [x, yy] = run[0].split(',').map(Number);
			const left = Math.max(0, x - Math.max(6, step * 0.6));
			line += `M${left.toFixed(1)},${yy.toFixed(1)}L${run[0]}`;
			run = [];
			return;
		}
		line += `M${run.join('L')}`;
		const first = run[0].split(',')[0];
		const last = run[run.length - 1].split(',')[0];
		area += `M${first},${h}L${run.join('L')}L${last},${h}Z`;
		run = [];
	};
	vals.forEach((v, i) => {
		if (v == null) return flush();
		run.push(`${(i * step).toFixed(1)},${y(v)}`);
	});
	flush();
	const fails = history.flatMap((b, i) => (b.fail > 0 ? [{ x: Math.max(0, i * step - step / 2), w: Math.max(2, step) }] : []));
	return { line, area, fails };
}

// ---------- activity ----------

/** One row in the activity list: an event, or a burst of the same kind. */
export type ActivityRow = {
	key: string;
	kind: string;
	at: number;
	title: string;
	detail: string | null;
	count: number;
};

/** Within this many seconds, events of the same kind count as one burst. */
export const BURST_SECS = 120;

const BURST_TITLE: Record<string, (n: number) => string> = {
	down: (n) => `${n} services stopped answering`,
	up: (n) => `${n} services are back`,
	slow: (n) => `${n} services got slow`,
	normal: (n) => `${n} services are fast again`
};

/** The service's name, from a title like "Jellyfin stopped answering". */
function nameOf(e: HealthEvent): string {
	for (const tail of [' stopped answering', ' is back', ' got slow', ' is fast again']) {
		if (e.title.endsWith(tail)) return e.title.slice(0, -tail.length);
	}
	return e.title;
}

/**
 * Folds bursts (3 or more events of the same kind within 2 minutes, newest
 * first) into one row: "11 services stopped answering" naming the first few.
 */
export function groupEvents(events: HealthEvent[], minBurst = 3): ActivityRow[] {
	const rows: ActivityRow[] = [];
	let i = 0;
	while (i < events.length) {
		const first = events[i];
		let j = i + 1;
		if (BURST_TITLE[first.kind]) {
			while (j < events.length && events[j].kind === first.kind && first.at - events[j].at <= BURST_SECS) j++;
		}
		const run = events.slice(i, j);
		if (run.length >= minBurst) {
			const names = run.map(nameOf);
			const shown = names.slice(0, 3).join(', ');
			rows.push({
				key: `burst-${first.id}`,
				kind: first.kind,
				at: first.at,
				title: BURST_TITLE[first.kind](run.length),
				detail: names.length > 3 ? `${shown} and ${names.length - 3} more` : shown,
				count: run.length
			});
			i = j;
		} else {
			rows.push({ key: `ev-${first.id}`, kind: first.kind, at: first.at, title: first.title, detail: first.detail, count: 1 });
			i++;
		}
	}
	return rows;
}
