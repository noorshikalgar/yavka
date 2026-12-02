<script lang="ts">
	// What happened lately: services going down, coming back, slowing down,
	// and config reloads. Newest first, with the exact time on hover.
	import { Bell, CircleCheck, CircleX, Clock, FileCode, Gauge, TriangleAlert } from '@lucide/svelte';
	import { ago, groupEvents, type HealthEvent } from '#lib/health.ts';

	let { events, now }: { events: HealthEvent[]; now: number } = $props();
	const ICON = { down: CircleX, up: CircleCheck, slow: TriangleAlert, normal: Gauge, config: FileCode } as const;
	const shown = $derived(groupEvents(events).slice(0, 12));
</script>

<section class="panel" aria-labelledby="act-h">
	<div class="p-h">
		<Bell size={17} strokeWidth={1.75} />
		<h2 id="act-h">Activity</h2>
	</div>
	{#if shown.length}
		<ul>
			{#each shown as e (e.key)}
				{@const Icon = ICON[e.kind as keyof typeof ICON] ?? Bell}
				<li class="ev {e.kind}">
					<Icon size={18} strokeWidth={1.75} />
					<div>
						<p>{e.title}{#if e.count > 1}<span class="burst">at once</span>{/if}</p>
						<small>
							<Clock size={12} strokeWidth={1.75} />
							<time datetime={new Date(e.at * 1000).toISOString()} title={new Date(e.at * 1000).toLocaleString()}>
								{ago(e.at, now)}
							</time>
							{#if e.detail}· <span class="d">{e.detail}</span>{/if}
						</small>
					</div>
				</li>
			{/each}
		</ul>
	{:else}
		<p class="none">Nothing yet. When a service goes down, comes back or slows down, it shows up here.</p>
	{/if}
</section>

<style>
	.panel {
		background: var(--tile);
		border: 1px solid var(--line);
		border-radius: var(--r-lg);
	}
	.p-h {
		display: flex;
		align-items: center;
		gap: 9px;
		padding: 13px var(--s4);
		border-bottom: 1px solid var(--line);
		color: var(--accent);
	}
	h2 {
		margin: 0;
		font-size: var(--t-sm);
		font-weight: 700;
		letter-spacing: 0.1em;
		text-transform: uppercase;
		color: var(--text-2);
	}
	ul {
		list-style: none;
		margin: 0;
		padding: 6px 0;
	}
	.ev {
		display: grid;
		grid-template-columns: 22px 1fr;
		gap: 10px;
		padding: 9px var(--s4);
		animation: drop var(--slow) var(--ease);
	}
	@keyframes drop {
		from {
			opacity: 0;
			transform: translateY(-4px);
		}
	}
	.ev + .ev {
		border-top: 1px solid var(--line);
	}
	.ev > :global(.lucide) {
		margin-top: 1px;
		color: var(--muted);
	}
	.ev.down > :global(.lucide) {
		color: var(--down);
	}
	.ev.up > :global(.lucide),
	.ev.normal > :global(.lucide) {
		color: var(--ok);
	}
	.ev.slow > :global(.lucide) {
		color: var(--warn);
	}
	.ev:hover > :global(.lucide) {
		transform: scale(1.15);
	}
	p {
		margin: 0;
		font-size: var(--t-md);
		line-height: 1.4;
		color: var(--text);
		overflow-wrap: anywhere;
	}
	small {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 5px;
		margin-top: 2px;
		font-size: var(--t-sm);
		color: var(--faint);
	}
	time {
		font-family: var(--mono);
	}
	.d {
		overflow-wrap: anywhere;
	}
	.burst {
		margin-left: 6px;
		padding: 0 6px;
		border-radius: 999px;
		background: var(--raise);
		font-size: var(--t-xs);
		color: var(--muted);
		vertical-align: 1px;
	}
	.none {
		margin: 0;
		padding: var(--s4);
		font-size: var(--t-md);
		color: var(--muted);
	}
</style>
