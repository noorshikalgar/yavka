<script lang="ts">
	// One service: icon, name, address, description and tags. The whole tile
	// opens the service in a new tab. Live status arrives with health checks.
	import { ArrowUpRight, Link as LinkIcon } from '@lucide/svelte';
	import { iconFor } from '#lib/icons.ts';
	import { initials, type Service } from '#lib/dashboard.ts';

	let { service, delay = 0 }: { service: Service; delay?: number } = $props();
	const Icon = $derived(iconFor(service.icon));
</script>

<article class="tile" style:animation-delay="{delay}ms">
	<span class="tk a" aria-hidden="true"></span><span class="tk b" aria-hidden="true"></span>
	<div class="head">
		<div class="ico" aria-hidden="true">
			{#if Icon}<Icon size={20} strokeWidth={1.75} />{:else}<span class="mono-letters">{initials(service.name)}</span>{/if}
		</div>
		<div class="name">
			<a href={service.url} target="_blank" rel="noopener noreferrer" data-tile title="Open {service.name} in a new tab">
				{service.name}
			</a>
			<div class="host" title={service.host}><LinkIcon size={13} strokeWidth={1.75} /><span>{service.host}</span></div>
		</div>
		<span class="open" aria-hidden="true"><ArrowUpRight size={18} strokeWidth={1.75} /></span>
	</div>
	{#if service.description}
		<p class="desc" title={service.description}>{service.description}</p>
	{/if}
	{#if service.tags.length}
		<ul class="tags" aria-label="Tags">
			{#each service.tags as t (t)}<li>{t}</li>{/each}
		</ul>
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
	}
	@keyframes in {
		from {
			opacity: 0;
			transform: translateY(4px);
		}
	}
	.tile:hover,
	.tile:focus-within {
		background: var(--hover);
		border-color: var(--line-2);
		transform: translateY(-2px);
		box-shadow: 0 10px 24px rgba(0, 0, 0, 0.35);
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
	.name a {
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
	@media (hover: none) {
		.tile:hover {
			transform: none;
			box-shadow: none;
		}
	}
</style>
