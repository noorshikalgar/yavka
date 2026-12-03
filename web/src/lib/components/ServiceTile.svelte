<script lang="ts">
	// One service: what it is, whether it answers, and its last 24 hours.
	// The whole tile opens the service in a new tab; Retry checks it now.
	import { Activity, ArrowUpRight, CircleCheck, CircleDashed, CircleX, Clock, Container, Link as LinkIcon, LoaderCircle, PlugZap, RotateCw, Timer, TriangleAlert } from '@lucide/svelte';
	import { iconFor } from '#lib/icons.ts';
	import { initials, type Service } from '#lib/dashboard.ts';
	import { checkNow, clock, duration, pct, sparkline, type Status } from '#lib/health.ts';
	import { ApiError } from '#lib/api.ts';
	import { hostFor, linkFor } from '#lib/docker.ts';
	import { appName, widgetNote, type WidgetState } from '#lib/widgets.ts';

	let {
		service,
		status,
		widget,
		now,
		delay = 0,
		onstatus
	}: {
		service: Service;
		status?: Status;
		widget?: WidgetState;
		now: number;
		delay?: number;
		onstatus?: (s: Status) => void;
	} = $props();
	const wNote = $derived(widget ? widgetNote(widget, now) : null);

	const Icon = $derived(iconFor(service.icon));
	// A container tile without an address links to its port on this page's host.
	const loc = typeof location === 'undefined' ? { hostname: 'localhost' } : location;
	const href = $derived(linkFor(service, loc));
	const hostText = $derived(hostFor(service, loc));
	// A container check asks Docker; there is no answer time to show.
	const byContainer = $derived(status?.target?.startsWith('container ') ?? false);
	const health = $derived(service.checked ? (status?.state ?? 'pending') : 'off');
	const spark = $derived(status?.history?.length ? sparkline(status.history) : null);
	const label = $derived({ up: 'Online', slow: 'Slow', down: 'Down', pending: 'Checking', off: 'Not checked' }[health]);

	let retrying = $state(false);
	let retryError = $state('');

	async function retry() {
		retrying = true;
		retryError = '';
		try {
			onstatus?.(await checkNow(service.id));
		} catch (e) {
			retryError = e instanceof ApiError ? e.message : 'The check could not run.';
		} finally {
			retrying = false;
		}
	}
</script>

<article class="tile {health}" id="svc-{service.id.replace('/', '--')}" style:animation-delay="{delay}ms">
	<span class="tk a" aria-hidden="true"></span><span class="tk b" aria-hidden="true"></span>
	<div class="head">
		<div class="ico" aria-hidden="true">
			{#if Icon}<Icon size={20} strokeWidth={1.75} />{:else}<span class="mono-letters">{initials(service.name)}</span>{/if}
		</div>
		<div class="name">
			{#if href}
				<a {href} target="_blank" rel="noopener noreferrer" data-tile title="Open {service.name} in a new tab">
					{service.name}
				</a>
			{:else}
				<span class="plain">{service.name}</span>
			{/if}
			<div class="host" title={service.container ? `From the labels on the Docker container ${service.container}` : hostText}>
				{#if service.container}<Container size={13} strokeWidth={1.75} />{:else}<LinkIcon size={13} strokeWidth={1.75} />{/if}
				<span>{hostText || `container ${service.container}`}</span>
			</div>
		</div>
		{#if href}<span class="open" aria-hidden="true"><ArrowUpRight size={18} strokeWidth={1.75} /></span>{/if}
	</div>

	<div class="row">
		<span class="pill {health}">
			{#if health === 'up'}<CircleCheck size={15} strokeWidth={2} />
			{:else if health === 'slow'}<TriangleAlert size={15} strokeWidth={2} />
			{:else if health === 'down'}<CircleX size={15} strokeWidth={2} />
			{:else if health === 'pending'}<LoaderCircle class="spin" size={15} strokeWidth={2} />
			{:else}<CircleDashed size={15} strokeWidth={2} />{/if}
			{label}
		</span>
		{#if status && health !== 'off' && !byContainer}
			<span class="lat" title="Answer time of the last check, {status.checked_at ? clock(status.checked_at, now) : 'not yet'}">
				<Timer size={15} strokeWidth={1.75} />
				{#if health === 'down'}no answer{:else if status.latency_ms != null}{status.latency_ms}<small> ms</small>{:else}—{/if}
			</span>
		{/if}
	</div>

	{#if status && health === 'down'}
		<div class="note down">
			<Clock size={16} strokeWidth={1.75} />
			<span>
				{byContainer ? 'Not running for' : 'No answer for'} <b>{duration(now - (status.since ?? now))}</b>.
				{#if status.last_ok_at}Last seen at {clock(status.last_ok_at, now)}.{/if}
				{#if status.error}<span class="why">{status.error}</span>{/if}
			</span>
		</div>
	{:else if status && health === 'slow'}
		<div class="note slow">
			<Timer size={16} strokeWidth={1.75} />
			<span>Slower than usual.{#if status.baseline_ms} Normally <b>{status.baseline_ms} ms</b>.{/if}</span>
		</div>
	{:else if status && status.failures > 0}
		<div class="note miss">
			<TriangleAlert size={16} strokeWidth={1.75} />
			<span>Missed the last check; checking again.{#if status.error}<span class="why">{status.error}</span>{/if}</span>
		</div>
	{/if}

	{#if service.widget}
		<div class="wid" class:failed={!!wNote}>
			{#if widget?.fields.length}
				<dl class="n{Math.min(widget.fields.length, 4)}" aria-label="{appName(service.widget)} numbers">
					{#each widget.fields as f (f.label)}
						<div class="stat">
							<dt>{f.label}</dt>
							<dd class={f.tone ?? ''} title="{f.label}: {f.value}">{f.value}</dd>
						</div>
					{/each}
				</dl>
			{:else if !wNote}
				<p class="wait"><LoaderCircle class="spin" size={14} strokeWidth={2} />Reading {appName(service.widget)}…</p>
			{/if}
			{#if wNote}
				<p class="wfail" title={wNote.reason}>
					<PlugZap size={14} strokeWidth={1.75} />
					<span>{wNote.reason}{#if wNote.age} <span class="age">{wNote.age}</span>{/if}</span>
				</p>
			{/if}
		</div>
	{/if}

	{#if service.description}
		<p class="desc" title={service.description}>{service.description}</p>
	{/if}
	{#if service.tags.length}
		<ul class="tags" aria-label="Tags">
			{#each service.tags as t (t)}<li>{t}</li>{/each}
		</ul>
	{/if}

	{#if spark && health !== 'off'}
		<div class="chart">
			<svg viewBox="0 0 200 30" preserveAspectRatio="none" aria-hidden="true">
				<path class="ar" d={spark.area} />
				<path class="ln" d={spark.line} />
				{#each spark.fails as f, i (i)}<rect class="fl" x={f.x} y="27" width={f.w} height="3" />{/each}
			</svg>
			<div class="foot">
				<span><Activity size={13} strokeWidth={1.75} />{byContainer ? 'Running, 24 h' : 'Response, 24 h'}</span>
				<span title="Up over the last 7 days: {pct(status?.uptime_7d)}"><CircleCheck size={13} strokeWidth={1.75} /><b>{pct(status?.uptime_24h)}</b> up</span>
			</div>
		</div>
	{/if}

	{#if health === 'down'}
		<div class="acts">
			<button class="act" type="button" onclick={retry} disabled={retrying} aria-label="Check {service.name} now">
				<span class:spin={retrying}><RotateCw size={15} strokeWidth={2} /></span>{retrying ? 'Checking…' : 'Retry'}
			</button>
			{#if retryError}<span class="err" role="status">{retryError}</span>{/if}
		</div>
	{/if}
</article>

<style>
	.tile {
		position: relative;
		display: flex;
		flex-direction: column;
		gap: var(--s3);
		padding: var(--s4);
		background: var(--tile);
		border: 1px solid var(--line);
		border-radius: var(--r-lg);
		transition:
			background var(--fast),
			border-color var(--fast),
			transform var(--fast) var(--ease),
			box-shadow var(--fast);
		animation: in var(--slow) ease-out both;
		scroll-margin-top: var(--s5);
	}
	@keyframes in {
		from {
			opacity: 0;
			transform: translateY(4px);
		}
	}
	.tile.slow {
		border-color: var(--warn-line);
	}
	/* ---------- widget numbers ---------- */
	/* Two by two on a normal tile; four in a row only where they fit. */
	.wid {
		container-type: inline-size;
	}
	.wid dl {
		margin: 0;
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		gap: 1px;
		background: var(--line);
		border: 1px solid var(--line);
		border-radius: var(--r-md);
		overflow: hidden;
	}
	.wid dl.n1 {
		grid-template-columns: minmax(0, 1fr);
	}
	.wid dl.n3 {
		grid-template-columns: repeat(3, minmax(0, 1fr));
	}
	@container (min-width: 360px) {
		.wid dl.n4 {
			grid-template-columns: repeat(4, minmax(0, 1fr));
		}
	}
	.stat {
		padding: 6px 10px 7px;
		background: var(--raise);
		min-width: 0;
	}
	.stat dt {
		font-size: var(--t-xs);
		color: var(--muted);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.stat dd {
		margin: 2px 0 0;
		font: 600 var(--t-base) / 1.25 var(--mono);
		font-variant-numeric: tabular-nums;
		color: var(--text);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.stat dd.good {
		color: var(--ok);
	}
	.stat dd.warn {
		color: var(--warn);
	}
	.stat dd.bad {
		color: var(--down);
	}
	.wid.failed dl {
		opacity: 0.55;
	}
	.wait,
	.wfail {
		display: flex;
		align-items: flex-start;
		gap: 6px;
		margin: 0;
		font-size: var(--t-sm);
		color: var(--muted);
	}
	.wfail {
		margin-top: 6px;
		color: var(--text-2);
		display: -webkit-box;
		-webkit-line-clamp: 3;
		line-clamp: 3;
		-webkit-box-orient: vertical;
		overflow: hidden;
	}
	.wfail :global(.lucide) {
		color: var(--warn);
		vertical-align: -2px;
		margin-right: 4px;
	}
	.wait :global(.lucide) {
		margin-top: 2px;
	}
	.age {
		color: var(--muted);
	}
	.tile.down {
		border-color: var(--down-line);
		background: linear-gradient(180deg, var(--down-bg), var(--tile) 60%);
	}
	.tile:hover,
	.tile:focus-within {
		background: var(--hover);
		transform: translateY(-2px);
		box-shadow: 0 10px 24px rgba(0, 0, 0, 0.35);
	}
	.tile.up:hover,
	.tile.pending:hover,
	.tile.off:hover {
		border-color: var(--line-2);
	}
	.tile:target {
		outline: 2px solid var(--accent);
		outline-offset: 3px;
	}
	/* Corner ticks draw in on hover. Inside the tile, so neighbours never cover them. */
	.tk {
		position: absolute;
		width: 10px;
		height: 10px;
		border: solid var(--accent);
		opacity: 0;
		pointer-events: none;
		z-index: 2;
		transition:
			opacity var(--fast),
			transform var(--fast) var(--ease);
	}
	.tk.a {
		left: -1px;
		top: -1px;
		border-width: 2px 0 0 2px;
		border-top-left-radius: var(--r-lg);
		transform: translate(4px, 4px);
	}
	.tk.b {
		right: -1px;
		bottom: -1px;
		border-width: 0 2px 2px 0;
		border-bottom-right-radius: var(--r-lg);
		transform: translate(-4px, -4px);
	}
	.tile:hover .tk,
	.tile:focus-within .tk {
		opacity: 1;
		transform: none;
	}
	.head {
		display: flex;
		align-items: center;
		gap: var(--s3);
	}
	.ico {
		width: 40px;
		height: 40px;
		display: grid;
		place-items: center;
		flex: none;
		border-radius: var(--r-lg);
		background: var(--raise);
		border: 1px solid var(--line);
		color: var(--text-2);
		transition:
			color var(--fast),
			border-color var(--fast);
	}
	.mono-letters {
		font: 700 var(--t-md) var(--mono);
		letter-spacing: 0.02em;
	}
	.tile:hover .ico {
		color: var(--accent);
		border-color: var(--accent-line);
	}
	.tile:hover .ico :global(.lucide) {
		transform: translateY(-2px) rotate(-6deg);
	}
	.name {
		flex: 1;
		min-width: 0;
	}
	.name a,
	.plain {
		display: block;
		font-weight: 600;
		font-size: var(--t-lg);
		line-height: 1.25;
		text-decoration: none;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	/* The whole tile is the link. */
	.name a::after {
		content: '';
		position: absolute;
		inset: 0;
		border-radius: var(--r-lg);
		z-index: 1;
	}
	.name a:focus-visible {
		outline: none;
	}
	.tile:has(a:focus-visible) {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
	}
	.host {
		display: flex;
		align-items: center;
		gap: 5px;
		margin-top: 2px;
		font: var(--t-sm) var(--mono);
		color: var(--muted);
		min-width: 0;
	}
	.host span {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.host :global(.lucide) {
		color: var(--faint);
	}
	.open {
		color: var(--faint);
		flex: none;
	}
	.tile:hover .open :global(.lucide) {
		transform: translate(2px, -2px);
		color: var(--text);
	}

	.row {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: var(--s2);
	}
	.pill {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		height: 26px;
		padding: 0 9px 0 7px;
		border-radius: 999px;
		font-weight: 600;
		font-size: var(--t-sm);
	}
	.pill.up {
		color: var(--ok);
		background: var(--ok-bg);
	}
	.pill.slow {
		color: var(--warn);
		background: var(--warn-bg);
	}
	.pill.down {
		color: var(--down);
		background: var(--down-bg);
	}
	.pill.pending,
	.pill.off {
		color: var(--muted);
		background: var(--raise);
	}
	.lat {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		font: 600 var(--t-md) var(--mono);
		color: var(--text);
	}
	.lat small {
		font: var(--t-xs) var(--sans);
		color: var(--muted);
	}
	.lat :global(.lucide) {
		color: var(--faint);
	}
	.tile.slow .lat {
		color: var(--warn);
	}
	.tile.down .lat {
		color: var(--down);
		font-family: var(--sans);
	}

	.note {
		display: flex;
		gap: var(--s2);
		align-items: flex-start;
		padding: 9px 10px;
		border-radius: var(--r-md);
		font-size: var(--t-md);
		line-height: 1.4;
		color: var(--text-2);
	}
	.note > :global(.lucide) {
		flex: none;
		margin-top: 1px;
	}
	.note b {
		color: var(--text);
		font-weight: 600;
	}
	.note.down {
		background: var(--down-bg);
	}
	.note.down > :global(.lucide) {
		color: var(--down);
	}
	.note.slow {
		background: var(--warn-bg);
	}
	.note.slow > :global(.lucide),
	.note.miss > :global(.lucide) {
		color: var(--warn);
	}
	.note.miss {
		background: var(--raise);
	}
	.why {
		display: block;
		margin-top: 2px;
		font: var(--t-sm) var(--mono);
		color: var(--muted);
		overflow-wrap: anywhere;
	}

	.desc {
		margin: 0;
		font-size: var(--t-md);
		color: var(--text-2);
		line-height: 1.45;
		display: -webkit-box;
		-webkit-line-clamp: 2;
		line-clamp: 2;
		-webkit-box-orient: vertical;
		overflow: hidden;
	}
	.tags {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-wrap: wrap;
		gap: 6px;
	}
	.tags li {
		font: var(--t-xs) var(--mono);
		color: var(--muted);
		padding: 1px 8px;
		border: 1px solid var(--line);
		border-radius: 999px;
		background: var(--bg);
	}

	.chart {
		display: flex;
		flex-direction: column;
		gap: 4px;
		margin-top: auto;
	}
	.chart svg {
		display: block;
		width: 100%;
		height: 30px;
	}
	.ln {
		fill: none;
		stroke: var(--graph);
		stroke-width: 1.5;
		vector-effect: non-scaling-stroke;
		transition: stroke var(--fast);
	}
	.ar {
		fill: color-mix(in srgb, var(--text) 5%, transparent);
	}
	.fl {
		fill: var(--down);
	}
	.tile:hover .ln {
		stroke: var(--text-2);
	}
	.tile.slow .ln {
		stroke: var(--warn);
	}
	.tile.slow .ar {
		fill: var(--warn-bg);
	}
	.tile.down .ln {
		stroke: var(--down);
	}
	.foot {
		display: flex;
		justify-content: space-between;
		font-size: var(--t-sm);
		color: var(--muted);
	}
	.foot span {
		display: inline-flex;
		align-items: center;
		gap: 5px;
	}
	.foot :global(.lucide) {
		color: var(--faint);
	}
	.foot b {
		font: 600 var(--t-sm) var(--mono);
		color: var(--text-2);
	}

	.acts {
		position: relative;
		z-index: 3;
		display: flex;
		align-items: center;
		gap: var(--s2);
		flex-wrap: wrap;
	}
	.act {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		height: 32px;
		padding: 0 11px;
		border-radius: var(--r-md);
		border: 1px solid var(--line-2);
		background: var(--bg);
		color: var(--text);
		font-weight: 600;
		font-size: var(--t-sm);
		cursor: pointer;
		transition:
			border-color var(--fast),
			background var(--fast);
	}
	.act span {
		display: inline-flex;
		color: var(--muted);
	}
	.act:hover {
		border-color: var(--text-2);
		background: var(--raise);
	}
	.act:hover :global(.lucide) {
		transform: rotate(180deg);
		color: var(--text);
	}
	.act:disabled {
		cursor: progress;
		opacity: 0.7;
	}
	.err {
		font-size: var(--t-sm);
		color: var(--down);
	}
	@media (hover: none) {
		.tile:hover {
			transform: none;
			box-shadow: none;
		}
	}
</style>
