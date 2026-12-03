<script lang="ts">
	// A line diff: removed lines in red, added in green, unchanged runs folded.
	import { hunks, type DiffLine } from '#lib/config.ts';
	import { plural } from '#lib/dashboard.ts';

	let { diff }: { diff: DiffLine[] } = $props();
	const parts = $derived(hunks(diff, 3));
</script>

<div class="diff" role="table" aria-label="Changes">
	{#each parts as p, i (i)}
		{#if p.kind === 'skip'}
			<div class="skip" role="row"><span role="cell">{plural(p.count, 'unchanged line')}</span></div>
		{:else}
			<div class="row {p.kind}" role="row">
				<span class="n" role="cell">{p.a ?? ''}</span>
				<span class="n" role="cell">{p.b ?? ''}</span>
				<span class="sign" role="cell" aria-label={p.kind === 'add' ? 'added' : p.kind === 'del' ? 'removed' : 'same'}
					>{p.kind === 'add' ? '+' : p.kind === 'del' ? '−' : ''}</span
				>
				<span class="c" role="cell"><code>{p.text || ' '}</code></span>
			</div>
		{/if}
	{/each}
</div>

<style>
	.diff {
		font: var(--t-sm) / 1.6 var(--mono);
		border: 1px solid var(--line);
		border-radius: var(--r-md);
		background: var(--bg);
		overflow: auto;
		max-height: min(56vh, 560px);
	}
	.row {
		display: grid;
		grid-template-columns: 40px 40px 20px 1fr;
		min-width: max-content;
	}
	.n {
		padding: 0 8px;
		text-align: right;
		color: var(--faint);
		user-select: none;
	}
	.sign {
		text-align: center;
		user-select: none;
	}
	code {
		font: inherit;
		white-space: pre;
		padding-right: var(--s3);
		color: var(--text-2);
	}
	.add {
		background: var(--ok-bg);
	}
	.add .sign,
	.add code {
		color: var(--ok);
	}
	.del {
		background: var(--down-bg);
	}
	.del .sign,
	.del code {
		color: var(--down);
	}
	.skip {
		padding: 3px 12px 3px 100px;
		color: var(--faint);
		background: var(--raise);
		border-block: 1px solid var(--line);
		font-family: var(--sans);
		font-size: var(--t-xs);
	}
	.skip:first-child {
		border-top: 0;
	}
	.skip:last-child {
		border-bottom: 0;
	}
</style>
