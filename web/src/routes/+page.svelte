<script lang="ts">
	import { onMount, untrack } from 'svelte';
	import {
		Activity,
		CalendarDays,
		Check,
		CircleCheck,
		CircleX,
		Clock,
		Copy,
		FileCode,
		Keyboard,
		Layers,
		Lock,
		Radar,
		RotateCw,
		Search,
		SearchX,
		Timer,
		TriangleAlert,
		X,
		ArrowRight,
		WifiOff
	} from '@lucide/svelte';
	import { invalidate } from '$app/navigation';
	import Mark from '#lib/components/Mark.svelte';
	import Wordmark from '#lib/components/Wordmark.svelte';
	import ServerStatus from '#lib/components/ServerStatus.svelte';
	import ThemeSwitch from '#lib/components/ThemeSwitch.svelte';
	import AccountMenu from '#lib/components/AccountMenu.svelte';
	import ServiceTile from '#lib/components/ServiceTile.svelte';
	import Bookmarks from '#lib/components/Bookmarks.svelte';
	import ConfigProblems from '#lib/components/ConfigProblems.svelte';
	import Alert from '#lib/components/Alert.svelte';
	import ActivityList from '#lib/components/ActivityList.svelte';
	import HostPanel from '#lib/components/HostPanel.svelte';
	import DockerPanel from '#lib/components/DockerPanel.svelte';
	import { fetchDocker, type DockerInfo } from '#lib/docker.ts';
	import Scope from '#lib/components/Scope.svelte';
	import { Live } from '#lib/live.svelte.ts';
	import { ago, chips, duration, headline, issues, pct, summarize } from '#lib/health.ts';
	import { auth, isUnauthorized } from '#lib/api.ts';
	import { iconFor } from '#lib/icons.ts';
	import { filterGroups, filterLinks, plural, serviceCount, type Dashboard } from '#lib/dashboard.ts';
	import { staleNote } from '#lib/stale.ts';
	import KeyboardHelp from '#lib/components/KeyboardHelp.svelte';
	import { ARROWS, nextBox, typing } from '#lib/keys.ts';

	let { data } = $props();
	const entry = $derived(data.entry.kind === 'in' ? data.entry : null);
	// A failed refresh keeps the last dashboard on screen, marked as stale.
	let lastGood = $state<Dashboard | null>(null);
	$effect(() => {
		if (data.dashboard) lastGood = data.dashboard;
	});
	const dash = $derived(data.dashboard ?? lastGood);
	const refreshError = $derived(!data.dashboard && lastGood ? data.loadError : null);

	let query = $state('');
	let searchEl = $state<HTMLInputElement>();
	let copied = $state(false);
	let today = $state('');

	const live = new Live();
	// Only the first load seeds; after that the live stream is newer than any reload.
	live.seed(untrack(() => data.seed));
	const total = $derived(dash ? serviceCount(dash.groups) : 0);
	const shown = $derived(dash ? filterGroups(dash.groups, query, (id) => live.statuses.get(id)?.state) : []);
	const shownLinks = $derived(dash ? filterLinks(dash.bookmarks, query) : []);
	let helpOpen = $state(false);
	const shownCount = $derived(serviceCount(shown));
	const empty = $derived(!!dash && total === 0 && dash.bookmarks.length === 0);
	const allServices = $derived(dash ? dash.groups.flatMap((g) => g.services) : []);
	const checkedStatuses = $derived(allServices.filter((s) => s.checked).flatMap((s) => (live.statuses.has(s.id) ? [live.statuses.get(s.id)!] : [])));
	const sum = $derived(summarize(checkedStatuses));
	const problems = $derived(dash ? issues(dash.groups, live.statuses) : []);
	const head = $derived(headline({ ...sum, checked: allServices.filter((s) => s.checked).length, pending: sum.pending + Math.max(0, allServices.filter((s) => s.checked).length - sum.checked) }, problems.length));
	const scopeLabel = $derived(
		`Radar of ${plural(sum.checked, 'checked service')}: ${sum.up} up, ${sum.slow} slow, ${sum.down} down.`
	);
	const chipList = $derived(dash ? chips(dash.groups, problems) : []);
	/** "Only problems": the tiles that need a look, nothing else. */
	let onlyProblems = $state(false);
	const problemIds = $derived(new Set(problems.map((p) => p.service.id)));
	const visible = $derived(
		onlyProblems ? shown.map((g) => ({ ...g, services: g.services.filter((s) => problemIds.has(s.id)) })).filter((g) => g.services.length) : shown
	);
	const visibleCount = $derived(serviceCount(visible));
	// Nothing left to show: back to everything.
	$effect(() => {
		if (onlyProblems && problems.length === 0) onlyProblems = false;
	});
	const connState = $derived(live.connection === 'live' ? 'online' : 'checking');
	const stale = $derived(
		staleNote({ connection: live.connection, downSince: live.downSince, now: live.now, refreshError, statusError: live.statusError })
	);

	// Docker, for admins: read again whenever the dashboard changes.
	let docker = $state<DockerInfo | null>(null);
	$effect(() => {
		if (!entry?.me.is_admin || dash?.revision == null) return;
		fetchDocker()
			.then((d) => (docker = d))
			.catch(() => {
				/* the panel keeps what it had */
			});
	});

	const canCopy = typeof navigator !== 'undefined' && !!navigator.clipboard && window.isSecureContext;

	const EXAMPLE = `groups:
  - name: Infrastructure
    services:
      - name: Proxmox VE
        url: https://pve.lan:8006

bookmarks:
  - name: Router
    url: http://192.168.1.1`;

	// A session that ended elsewhere sends this page back to sign-in.
	$effect(() => {
		if (data.signedOut) untrack(() => invalidate('yavka:session'));
	});

	onMount(() => {
		today = new Date().toLocaleDateString([], { weekday: 'long', day: 'numeric', month: 'long' });
		// Health and config changes arrive over the live stream; a slow poll is
		// the fallback. The session (and the server) is checked every 30 s.
		live.start({ dashboard: () => invalidate('yavka:dashboard'), signout: () => invalidate('yavka:session') });
		const refresh = setInterval(() => invalidate('yavka:dashboard'), 60_000);
		const heartbeat = setInterval(async () => {
			try {
				if (!(await auth.session()).user) invalidate('yavka:session');
			} catch (e) {
				// Signed out: back to sign-in. Unreachable: stay, and the banner says so.
				if (isUnauthorized(e)) invalidate('yavka:session');
			}
		}, 30_000);
		const onFocus = () => invalidate('yavka:dashboard');
		window.addEventListener('focus', onFocus);
		return () => {
			live.stop();
			clearInterval(refresh);
			clearInterval(heartbeat);
			window.removeEventListener('focus', onFocus);
		};
	});

	function onKey(e: KeyboardEvent) {
		if (e.ctrlKey || e.metaKey || e.altKey || document.querySelector('dialog[open]')) return;
		if (e.key === '/' && !typing(e.target)) {
			e.preventDefault();
			searchEl?.focus();
			searchEl?.select();
		} else if (e.key === 'Escape' && e.target === searchEl) {
			query = '';
			searchEl?.blur();
		} else if (/^[1-9]$/.test(e.key) && !typing(e.target)) {
			const links = document.querySelectorAll<HTMLAnchorElement>('a[data-tile]');
			links[Number(e.key) - 1]?.focus();
		} else if (e.key === 'Enter' && e.target === searchEl && shownCount > 0) {
			// Enter in search jumps to the first match.
			document.querySelector<HTMLAnchorElement>('a[data-tile]')?.focus();
		} else if (e.key === '?' && !typing(e.target)) {
			e.preventDefault();
			helpOpen = true;
		} else if (e.key === 'p' && !typing(e.target) && (problems.length || onlyProblems)) {
			onlyProblems = !onlyProblems;
		} else if (e.key in ARROWS && (e.target as HTMLElement | null)?.matches?.('a[data-tile]')) {
			// Arrow keys move between tiles, following the grid on screen.
			const links = [...document.querySelectorAll<HTMLAnchorElement>('a[data-tile]')];
			const tiles = links.map((a) => a.closest('article') ?? a);
			const boxes = tiles.map((t) => {
				const r = t.getBoundingClientRect();
				return { x: r.left, y: r.top + window.scrollY, w: r.width, h: r.height };
			});
			const to = nextBox(boxes, links.indexOf(e.target as HTMLAnchorElement), ARROWS[e.key]);
			if (to >= 0) {
				e.preventDefault();
				links[to].focus();
				tiles[to].scrollIntoView({ block: 'nearest', behavior: 'auto' });
			}
		}
	}

	function showProblems() {
		onlyProblems = true;
		document.getElementById('groups-top')?.scrollIntoView({ behavior: matchMedia('(prefers-reduced-motion: reduce)').matches ? 'auto' : 'smooth' });
	}

	/** Scrolls to a tile and focuses its link. */
	function goTo(id: string) {
		const el = document.getElementById(`svc-${id.replace('/', '--')}`);
		el?.scrollIntoView({ behavior: matchMedia('(prefers-reduced-motion: reduce)').matches ? 'auto' : 'smooth', block: 'center' });
		el?.querySelector<HTMLAnchorElement>('a[data-tile]')?.focus({ preventScroll: true });
	}

	async function copyExample() {
		try {
			await navigator.clipboard.writeText(EXAMPLE);
			copied = true;
			setTimeout(() => (copied = false), 1600);
		} catch {
			/* the example is on screen */
		}
	}
</script>

<svelte:window onkeydown={onKey} />
<KeyboardHelp bind:open={helpOpen} />
<svelte:head><title>{dash?.title ?? 'Yavka'}</title></svelte:head>

{#if entry}
	<div class="wrap">
		<header>
			<a class="brand" href="/" aria-label="Yavka home">
				<Mark />
				<Wordmark />
			</a>

			<label class="search" class:off={total === 0}>
				<Search size={18} strokeWidth={1.75} />
				<input
					bind:this={searchEl}
					bind:value={query}
					type="search"
					placeholder={total ? `Search ${plural(total, 'service')}` : 'Add services first, then search them'}
					disabled={total === 0}
					aria-label="Search services"
					aria-controls="lab"
					autocomplete="off"
					spellcheck="false"
				/>
				{#if query}
					<button class="clear" type="button" onclick={() => ((query = ''), searchEl?.focus())} aria-label="Clear search">
						<X size={16} strokeWidth={2} />
					</button>
				{:else}
					<kbd aria-hidden="true">/</kbd>
				{/if}
			</label>

			<div class="hright">
				<ServerStatus state={connState} version={entry.version} label={live.connection === 'reconnecting' ? 'Reconnecting' : undefined} />
				<ThemeSwitch />
				<AccountMenu me={entry.me} />
			</div>
		</header>

		{#if stale && dash}
			<div class="stale" role="status">
				<WifiOff size={18} strokeWidth={1.75} />
				<p><b>{stale.title}.</b> <span>{stale.detail}</span></p>
			</div>
		{/if}

		<main id="lab">
			{#if dash}
				<section class="hero" class:with-scope={sum.checked > 0} aria-labelledby="title">
					<div class="hero-text">
						<p class="eyebrow">
							<CalendarDays size={15} strokeWidth={1.75} /><span>{dash.title} · {today}</span>
							{#if sum.lastCheck}<span class="sep">·</span><span title={new Date(sum.lastCheck * 1000).toLocaleString()}>checked {ago(sum.lastCheck, live.now)}</span>{/if}
						</p>
						<h1 id="title" aria-live="polite">{head.text}{#if head.accent}<em>{head.accent}</em>{/if}{head.accent ? '.' : ''}</h1>
						<p class="lede">{head.lede}</p>

						{#if chipList.length}
							<ul class="issues" aria-label="Services that need a look">
								{#each chipList as c, i (i)}
									<li>
										{#if c.kind === 'service'}
											{@const p = c.issue}
											<a class="issue {p.status.state}" href="#svc-{p.service.id.replace('/', '--')}" onclick={(e) => (e.preventDefault(), goTo(p.service.id))}>
												{#if p.status.state === 'down'}<CircleX class="lead" size={18} strokeWidth={1.75} />{:else}<TriangleAlert class="lead" size={18} strokeWidth={1.75} />{/if}
												<b>{p.service.name}</b>
												<span>
													{p.status.state === 'down'
														? `no answer for ${duration(live.now - (p.status.since ?? live.now))}`
														: `slow, ${p.status.latency_ms} ms`}
												</span>
												<ArrowRight class="go" size={15} strokeWidth={2} />
											</a>
										{:else if c.kind === 'group'}
											<a class="issue down" href="#g-{c.group.id}" onclick={(e) => (e.preventDefault(), goTo(c.firstId))}>
												<CircleX class="lead" size={18} strokeWidth={1.75} />
												<b>{c.group.name}</b><span>all {c.down} down</span>
												<ArrowRight class="go" size={15} strokeWidth={2} />
											</a>
										{:else}
											<button class="issue more" type="button" onclick={showProblems}>
												<b>+{c.count} more</b><span>show only problems</span>
												<ArrowRight class="go" size={15} strokeWidth={2} />
											</button>
										{/if}
									</li>
								{/each}
							</ul>
						{/if}

						{#if sum.checked > 0}
							<div class="kpis">
								<div class="kpi">
									<div class="kpi-h"><CircleCheck size={15} strokeWidth={1.75} />Answering</div>
									<div class="n">{sum.up + sum.slow}<small>of {sum.checked}</small></div>
									<div class="sub">{sum.slow ? `incl. ${sum.slow} slow` : "services up"}</div>
								</div>
								<div class="kpi">
									<div class="kpi-h"><Activity size={15} strokeWidth={1.75} />Uptime</div>
									<div class="n">{pct(sum.uptime7d).replace('%', '')}<small>%</small></div>
									<div class="sub">last 7 days</div>
								</div>
								<div class="kpi">
									<div class="kpi-h"><Timer size={15} strokeWidth={1.75} />Response</div>
									<div class="n">{sum.medianMs ?? '—'}<small>ms</small></div>
									<div class="sub">median, last checks</div>
								</div>
								<div class="kpi">
									<div class="kpi-h"><Clock size={15} strokeWidth={1.75} />Last check</div>
									<div class="n small-n" title={sum.lastCheck ? new Date(sum.lastCheck * 1000).toLocaleString() : undefined}>{sum.lastCheck ? ago(sum.lastCheck, live.now) : '—'}</div>
									<div class="sub">{plural(total, 'service')} in {plural(dash.groups.length, 'group')}</div>
								</div>
							</div>
						{/if}
						<ConfigProblems config={dash.config} />
					</div>
					{#if sum.checked > 0}
						<div class="hero-scope">
							<Scope services={allServices} statuses={live.statuses} summary={scopeLabel} />
							<div class="legend" aria-hidden="true">
								<span><CircleCheck size={15} strokeWidth={2} />Online <b>{sum.up}</b></span>
								<span><TriangleAlert size={15} strokeWidth={2} />Slow <b>{sum.slow}</b></span>
								<span><CircleX size={15} strokeWidth={2} />Down <b>{sum.down}</b></span>
							</div>
						</div>
					{/if}
				</section>

				{#if empty}
					<section class="empty" aria-labelledby="empty-h">
						<div class="ico"><Radar size={26} strokeWidth={1.75} /></div>
						<h2 id="empty-h">No services yet</h2>
						<p class="lede">
							Add them to <code>{dash.config.file ?? 'config.yml'}</code>. Yavka picks up the change a moment after you save.
						</p>
						<div class="snippet">
							<div class="snip-h">
								<FileCode size={15} strokeWidth={1.75} /><span>For example</span>
								{#if canCopy}
									<button type="button" onclick={copyExample} aria-label="Copy the example" title="Copy the example">
										{#if copied}<Check size={15} strokeWidth={2} />{:else}<Copy size={15} strokeWidth={1.75} />{/if}
									</button>
								{/if}
							</div>
							<pre>{EXAMPLE}</pre>
						</div>
					</section>
				{:else}
					<div class="body with-aside">
						<div class="groups" id="groups-top">
							{#if problems.length}
								<div class="view" role="group" aria-label="Which services to show">
									<button type="button" aria-pressed={!onlyProblems} onclick={() => (onlyProblems = false)}>All services</button>
									<button type="button" aria-pressed={onlyProblems} onclick={() => (onlyProblems = true)}>
										Only problems <span class="n">{problems.length}</span>
									</button>
								</div>
							{/if}
							{#if query && shownCount === 0}
								<div class="nomatch" role="status">
									<SearchX size={22} strokeWidth={1.75} />
									<p>No service matches <b>“{query}”</b>.</p>
									<button class="btn" type="button" onclick={() => ((query = ''), searchEl?.focus())}>Clear search</button>
								</div>
							{:else}
								{#if query}
									<p class="count" role="status">{shownCount} of {plural(total, 'service')} match</p>
								{/if}
								{#if onlyProblems && visibleCount === 0}
									<p class="count" role="status">No problems match the search.</p>
								{/if}
								{#each visible as g (g.id)}
									{@const GIcon = iconFor(g.icon) ?? Layers}
									<section class="group" aria-labelledby="g-{g.id}">
										<div class="group-h">
											<GIcon size={17} strokeWidth={1.75} />
											<h2 id="g-{g.id}">{g.name}</h2>
											<span class="cnt">{g.services.length}</span>
										</div>
										{#if g.services.length}
											<div class="tiles">
												{#each g.services as s, i (s.id)}
													<ServiceTile service={s} status={live.statuses.get(s.id)} widget={live.widgets.get(s.id)} now={live.now} delay={Math.min(i, 12) * 25} onstatus={(x) => live.put(x)} />
												{/each}
											</div>
										{:else}
											<p class="hint">No services in this group yet.</p>
										{/if}
									</section>
								{/each}
							{/if}
						</div>
						<aside>
							<HostPanel stats={live.host} error={live.hostError} />
							{#if docker?.enabled}<DockerPanel info={docker} />{/if}
							<ActivityList events={live.events} now={live.now} />
							{#if shownLinks.length}<Bookmarks links={shownLinks} />{/if}
						</aside>
					</div>
				{/if}
			{:else}
				<section class="empty">
					<Alert>{data.loadError ?? 'Could not load the dashboard.'}</Alert>
					<button class="btn retry" type="button" onclick={() => invalidate('yavka:dashboard')}>
						<RotateCw size={16} strokeWidth={2} />Try again
					</button>
				</section>
			{/if}
		</main>

		<footer>
			<span><Keyboard size={15} strokeWidth={1.75} /><kbd>/</kbd> search</span>
			<span><kbd>1</kbd>–<kbd>9</kbd> jump to a service</span>
			<button class="keys" type="button" onclick={() => (helpOpen = true)}><kbd>?</kbd> all shortcuts</button>
			<span class="r"><Lock size={15} strokeWidth={1.75} />Yavka {entry.version} · API keys stay on the server</span>
		</footer>
	</div>
{/if}

<style>
	.wrap {
		/* The side column (radar above, server panel below) and its gap. */
		--side-w: 300px;
		--side-gap: var(--s6);
		max-width: 1360px;
		min-height: 100vh;
		margin: 0 auto;
		padding: var(--s5) var(--s6) var(--s6);
		display: flex;
		flex-direction: column;
	}

	/* ---------- header ---------- */
	header {
		display: flex;
		align-items: center;
		gap: var(--s5);
		padding-bottom: 20px;
		border-bottom: 1px solid var(--line);
	}
	.brand {
		display: flex;
		align-items: center;
		gap: var(--s3);
		min-height: 32px;
		text-decoration: none;
		border-radius: var(--r-md);
	}
	.brand:hover :global(.mark) {
		transform: rotate(-20deg);
	}
	.search {
		flex: 1;
		max-width: 460px;
		margin: 0 auto;
		position: relative;
		color: var(--muted);
	}
	.search > :global(.lucide) {
		position: absolute;
		left: 13px;
		top: 50%;
		translate: 0 -50%;
		pointer-events: none;
	}
	.search:focus-within > :global(.lucide) {
		transform: rotate(-12deg) scale(1.1);
		color: var(--accent);
	}
	.search input {
		width: 100%;
		height: 42px;
		background: var(--tile);
		border: 1px solid var(--line-2);
		border-radius: var(--r-md);
		color: var(--text);
		font: var(--t-base) var(--sans);
		padding: 0 48px 0 40px;
		outline: none;
		transition:
			border-color var(--fast),
			background var(--fast);
	}
	.search input::-webkit-search-cancel-button {
		display: none;
	}
	.search input::placeholder {
		color: var(--faint);
	}
	.search input:hover {
		border-color: var(--graph);
	}
	.search input:focus {
		border-color: var(--accent);
		background: var(--hover);
	}
	.search.off {
		color: var(--faint);
	}
	.search.off input {
		cursor: not-allowed;
		border-color: var(--line);
	}
	.search kbd,
	.search .clear {
		position: absolute;
		right: 8px;
		top: 50%;
		translate: 0 -50%;
	}
	.search.off kbd {
		opacity: 0.6;
	}
	.clear {
		width: 28px;
		height: 28px;
		display: grid;
		place-items: center;
		border: 0;
		border-radius: var(--r-sm);
		background: none;
		color: var(--muted);
		cursor: pointer;
	}
	.clear:hover {
		color: var(--text);
		background: var(--raise);
	}
	.clear:hover :global(.lucide) {
		transform: rotate(90deg);
	}
	.hright {
		display: flex;
		align-items: center;
		gap: var(--s3);
	}

	/* ---------- hero ---------- */
	main {
		flex: 1;
		padding-bottom: var(--s6);
	}
	/* The hero uses the same two columns and gap as the body below it, so the
	   summary numbers end where the tiles end, and the radar sits right above
	   the side panel. */
	.hero {
		padding: var(--s6) 0 var(--s5);
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		gap: var(--side-gap);
		align-items: center;
	}
	.hero.with-scope {
		grid-template-columns: minmax(0, 1fr) var(--side-w);
	}
	.hero-scope {
		display: flex;
		flex-direction: column;
		align-items: center;
		gap: var(--s3);
	}
	.legend {
		display: flex;
		gap: var(--s4);
		font-size: var(--t-md);
		color: var(--text-2);
	}
	.legend span {
		display: inline-flex;
		align-items: center;
		gap: 6px;
	}
	.legend span:nth-child(1) :global(.lucide) {
		color: var(--ok);
	}
	.legend span:nth-child(2) :global(.lucide) {
		color: var(--warn);
	}
	.legend span:nth-child(3) :global(.lucide) {
		color: var(--down);
	}
	.legend b {
		font: 600 var(--t-md) var(--mono);
		color: var(--text);
	}
	.sep {
		color: var(--faint);
	}
	h1 em {
		font-style: normal;
		color: var(--accent);
	}
	.issues {
		list-style: none;
		margin: var(--s4) 0 0;
		padding: 0;
		display: flex;
		flex-wrap: wrap;
		gap: 10px;
	}
	.issue {
		display: inline-flex;
		align-items: center;
		gap: 9px;
		min-height: 40px;
		padding: 8px 12px;
		border-radius: var(--r-md);
		border: 1px solid;
		text-decoration: none;
		font-size: var(--t-md);
		transition: background var(--fast);
	}
	.issue b {
		font-weight: 600;
	}
	.issue span {
		color: var(--text-2);
	}
	.issue.down {
		color: var(--down);
		border-color: var(--down-line);
		background: var(--down-bg);
	}
	.issue.slow {
		color: var(--warn);
		border-color: var(--warn-line);
		background: var(--warn-bg);
	}
	.issue.more {
		color: var(--text);
		border-color: var(--line-2);
		background: var(--raise);
		font: inherit;
		font-size: var(--t-md);
		cursor: pointer;
	}
	.issue:hover {
		background: var(--hover);
	}
	.view {
		display: inline-flex;
		gap: 2px;
		padding: 3px;
		margin-bottom: var(--s5);
		border: 1px solid var(--line);
		border-radius: var(--r-md);
		background: var(--tile);
	}
	.view button {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		height: 32px;
		padding: 0 12px;
		border: 0;
		border-radius: var(--r-sm);
		background: none;
		color: var(--muted);
		font-size: var(--t-md);
		font-weight: 600;
		cursor: pointer;
	}
	.view button:hover {
		color: var(--text);
	}
	.view button[aria-pressed='true'] {
		background: var(--raise);
		color: var(--text);
		box-shadow: inset 0 0 0 1px var(--line-2);
	}
	.view .n {
		font: 600 var(--t-xs) var(--mono);
		padding: 0 6px;
		border-radius: 999px;
		background: var(--down-bg);
		color: var(--down);
	}
	.issue :global(.go) {
		color: var(--muted);
	}
	.issue:hover :global(.go) {
		transform: translateX(3px);
		color: var(--text);
	}
	.issue:hover :global(.lead) {
		transform: scale(1.12);
	}
	.kpis {
		display: grid;
		grid-template-columns: repeat(4, minmax(0, 1fr));
		gap: var(--s3);
		margin-top: var(--s5);
	}
	.kpi {
		padding: 14px var(--s4);
		background: var(--tile);
		border: 1px solid var(--line);
		border-radius: var(--r-md);
	}
	.kpi-h {
		display: flex;
		align-items: center;
		gap: var(--s2);
		font-size: var(--t-md);
		color: var(--muted);
	}
	.kpi-h :global(.lucide) {
		color: var(--faint);
	}
	.kpi:hover .kpi-h :global(.lucide) {
		transform: scale(1.15);
		color: var(--accent);
	}
	.kpi .n {
		margin-top: 6px;
		font: 600 var(--t-2xl) / 1.1 var(--mono);
		color: var(--text);
		white-space: nowrap;
	}
	.kpi .n.small-n {
		font-size: 20px;
		padding: 4px 0;
	}
	.kpi .n small {
		font-size: var(--t-base);
		font-weight: 400;
		color: var(--muted);
		margin-left: 3px;
	}
	.kpi .sub {
		margin-top: 4px;
		font-size: var(--t-sm);
		color: var(--faint);
	}
	.eyebrow {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 2px var(--s2);
		margin: 0;
		font-size: var(--t-md);
		color: var(--muted);
		min-height: 1.5em;
	}
	.eyebrow :global(.lucide) {
		color: var(--faint);
	}
	h1 {
		margin: var(--s2) 0 var(--s1);
		font-size: var(--t-3xl);
		line-height: 1.15;
		font-weight: 600;
		letter-spacing: -0.01em;
		overflow-wrap: anywhere;
	}
	.lede {
		margin: 0;
		font-size: var(--t-xl);
		color: var(--text-2);
	}

	/* ---------- groups ---------- */
	.body {
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		gap: var(--side-gap);
		align-items: start;
	}
	.body.with-aside {
		grid-template-columns: minmax(0, 1fr) var(--side-w);
	}
	aside {
		position: sticky;
		top: var(--s4);
		display: flex;
		flex-direction: column;
		gap: var(--s5);
	}
	.group {
		margin-bottom: var(--s6);
	}
	.group-h {
		display: flex;
		align-items: center;
		gap: 10px;
		margin-bottom: 14px;
		color: var(--accent);
	}
	.group-h h2 {
		margin: 0;
		font-size: var(--t-sm);
		font-weight: 700;
		letter-spacing: 0.1em;
		text-transform: uppercase;
		color: var(--text-2);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.group-h .cnt {
		font: 500 var(--t-sm) var(--mono);
		color: var(--muted);
		background: var(--raise);
		border: 1px solid var(--line);
		border-radius: 999px;
		padding: 0 8px;
	}
	.group-h::after {
		content: '';
		flex: 1;
		height: 1px;
		background: var(--line);
	}
	.tiles {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(260px, 1fr));
		gap: var(--s3);
	}
	.count {
		margin: 0 0 var(--s4);
		font-size: var(--t-md);
		color: var(--muted);
	}
	.nomatch {
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		gap: var(--s3);
		padding: var(--s5);
		border: 1px dashed var(--line-2);
		border-radius: var(--r-lg);
		color: var(--muted);
	}
	.nomatch p {
		margin: 0;
		color: var(--text-2);
	}
	.nomatch b {
		color: var(--text);
		font-weight: 600;
		overflow-wrap: anywhere;
	}

	/* ---------- empty ---------- */
	.empty {
		max-width: 640px;
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		gap: var(--s3);
	}
	.ico {
		width: 52px;
		height: 52px;
		display: grid;
		place-items: center;
		border-radius: var(--r-lg);
		background: var(--raise);
		border: 1px solid var(--accent-line);
		color: var(--accent);
	}
	.empty:hover .ico :global(.lucide) {
		transform: scale(1.08) rotate(-8deg);
	}
	.empty h2 {
		margin: 0;
		font-size: var(--t-2xl);
		font-weight: 600;
	}
	code {
		font-family: var(--mono);
		font-size: 0.92em;
		color: var(--second);
		overflow-wrap: anywhere;
	}
	.snippet {
		width: 100%;
		border: 1px solid var(--line);
		border-radius: var(--r-lg);
		background: var(--tile);
		overflow: hidden;
	}
	.snip-h {
		display: flex;
		align-items: center;
		gap: var(--s2);
		padding: var(--s2) var(--s3);
		border-bottom: 1px solid var(--line);
		font-size: var(--t-sm);
		color: var(--muted);
	}
	.snip-h button {
		margin-left: auto;
		width: 30px;
		height: 30px;
		display: grid;
		place-items: center;
		border-radius: var(--r-sm);
		border: 1px solid var(--line);
		background: none;
		color: var(--muted);
		cursor: pointer;
	}
	.snip-h button:hover {
		color: var(--text);
		border-color: var(--line-2);
	}
	.snip-h button:hover :global(.lucide) {
		transform: translateY(-1px);
	}
	pre {
		margin: 0;
		padding: var(--s3) var(--s4);
		font: var(--t-md) / 1.6 var(--mono);
		color: var(--text-2);
		overflow-x: auto;
	}
	.retry:hover :global(.lucide) {
		transform: rotate(180deg);
	}
	.hint {
		margin: 0;
		font-size: var(--t-md);
		color: var(--muted);
	}

	/* ---------- footer ---------- */
	footer {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: var(--s4);
		padding-top: 18px;
		border-top: 1px solid var(--line);
		font-size: var(--t-md);
		color: var(--muted);
	}
	footer span {
		display: inline-flex;
		align-items: center;
		gap: 7px;
	}
	footer .r {
		margin-left: auto;
	}
	.keys {
		display: inline-flex;
		align-items: center;
		gap: 7px;
		min-height: 32px;
		padding: 0 6px;
		margin: -5px -6px;
		border: 0;
		border-radius: var(--r-sm);
		background: none;
		color: inherit;
		font: inherit;
		cursor: pointer;
	}
	.keys:hover {
		color: var(--text);
		background: var(--hover);
	}
	.keys:focus-visible {
		outline: 2px solid var(--accent);
	}
	footer :global(.lucide) {
		color: var(--faint);
	}

	/* ---------- out of date ---------- */
	.stale {
		display: flex;
		align-items: flex-start;
		gap: var(--s3);
		margin-top: var(--s4);
		padding: 12px var(--s4);
		background: var(--warn-bg);
		border: 1px solid var(--warn-line);
		border-radius: var(--r-lg);
		color: var(--text);
		animation: drop var(--slow) var(--ease) both;
	}
	.stale :global(.lucide) {
		flex: none;
		margin-top: 2px;
		color: var(--warn);
	}
	.stale p {
		margin: 0;
		font-size: var(--t-md);
		line-height: 1.45;
	}
	.stale span {
		color: var(--text-2);
	}
	@keyframes drop {
		from {
			opacity: 0;
			transform: translateY(-4px);
		}
	}

	/* Touch screens have no keyboard shortcuts to show. */
	@media (hover: none) and (pointer: coarse) {
		footer span:not(.r),
		footer .keys {
			display: none;
		}
	}

	/* ---------- smaller screens ---------- */
	@media (max-width: 1180px) {
		.kpis {
			grid-template-columns: repeat(2, minmax(0, 1fr));
		}
	}
	/* The side column folds under the tiles; the radar moves under the
	   headline, smaller and beside its legend, so both halves stay one column
	   and their edges still line up. */
	@media (max-width: 1080px) {
		.body.with-aside,
		.hero.with-scope {
			grid-template-columns: minmax(0, 1fr);
		}
		.hero {
			gap: var(--s5);
		}
		aside {
			position: static;
		}
		.kpis {
			grid-template-columns: repeat(4, minmax(0, 1fr));
		}
		.hero-scope {
			order: 2;
			flex-direction: row;
			justify-content: center;
			gap: var(--s5);
		}
		.hero-scope :global(.scope) {
			max-width: 168px;
		}
		.legend {
			flex-direction: column;
			gap: var(--s2);
		}
	}
	@media (max-width: 760px) {
		.wrap {
			padding: var(--s4);
		}
		header {
			flex-wrap: wrap;
			gap: var(--s3);
		}
		.search {
			order: 3;
			flex-basis: 100%;
			max-width: none;
		}
		.hright {
			margin-left: auto;
			gap: var(--s2);
		}
		.hero,
		.hero.with-scope {
			padding: var(--s5) 0 var(--s4);
		}
		.kpis {
			grid-template-columns: repeat(2, minmax(0, 1fr));
		}
		h1 {
			font-size: 29px;
		}
		.lede {
			font-size: var(--t-lg);
		}
		.tiles {
			grid-template-columns: minmax(0, 1fr);
		}
		footer span:not(.r),
		footer .keys {
			display: none;
		}
		footer .r {
			margin-left: 0;
		}
	}
</style>
