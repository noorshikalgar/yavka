<script lang="ts">
	import { ArrowUpRight, Bookmark, Link as LinkIcon } from '@lucide/svelte';
	import { iconFor } from '#lib/icons.ts';
	import type { Link } from '#lib/dashboard.ts';

	let { links }: { links: Link[] } = $props();
</script>

<section class="panel" aria-labelledby="bm-h">
	<div class="p-h">
		<Bookmark size={17} strokeWidth={1.75} />
		<h2 id="bm-h">Bookmarks</h2>
		<span class="cnt">{links.length}</span>
	</div>
	<ul>
		{#each links as l (l.id)}
			{@const Icon = iconFor(l.icon) ?? LinkIcon}
			<li>
				<a class="bm" href={l.url} target="_blank" rel="noopener noreferrer" title="Open {l.name} in a new tab">
					<span class="ic"><Icon size={17} strokeWidth={1.75} /></span>
					<span class="nm">{l.name}</span>
					<span class="host">{l.host}</span>
					<span class="go"><ArrowUpRight size={15} strokeWidth={1.75} /></span>
				</a>
			</li>
		{/each}
	</ul>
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
	.cnt {
		margin-left: auto;
		font: 500 var(--t-sm) var(--mono);
		color: var(--muted);
	}
	ul {
		list-style: none;
		margin: 0;
		padding: 6px 0;
	}
	.bm {
		display: flex;
		align-items: center;
		gap: 11px;
		min-height: 40px;
		padding: 8px var(--s4);
		text-decoration: none;
		transition: background var(--fast);
	}
	.ic {
		display: inline-flex;
		color: var(--muted);
	}
	.nm {
		font-size: var(--t-md);
		color: var(--text);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.host {
		margin-left: auto;
		font: var(--t-sm) var(--mono);
		color: var(--faint);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
		max-width: 45%;
	}
	.go {
		display: inline-flex;
		color: var(--faint);
		opacity: 0;
		transition: opacity var(--fast);
	}
	.bm:hover,
	.bm:focus-visible {
		background: var(--hover);
	}
	.bm:hover .ic :global(.lucide) {
		transform: translateX(2px);
		color: var(--accent);
	}
	.bm:hover .go,
	.bm:focus-visible .go {
		opacity: 1;
	}
	.bm:hover .go :global(.lucide) {
		transform: translate(2px, -2px);
		color: var(--text);
	}
</style>
