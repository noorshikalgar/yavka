<script lang="ts">
	// What is wrong in the config, with file and line, for the admin to fix.
	import { ChevronRight, CircleX, FileWarning, TriangleAlert } from '@lucide/svelte';
	import { plural, where, type Dashboard } from '#lib/dashboard.ts';
	import { editorHref } from '#lib/config.ts';

	let { config }: { config: Dashboard['config'] } = $props();
	const errors = $derived(config.errors);
	const warnings = $derived(config.warnings);
</script>

{#if errors.length}
	<section class="box error" role="alert" aria-labelledby="cfg-err-h">
		<div class="h">
			<FileWarning size={20} strokeWidth={1.75} />
			<div>
				<h2 id="cfg-err-h">The config has {plural(errors.length, 'problem')}</h2>
				<p>
					{config.loaded_at
						? 'The dashboard shows the last version that worked. Fix these and save; Yavka reloads on its own.'
						: 'Nothing can be shown until these are fixed. Save the file and Yavka reloads on its own.'}
				</p>
			</div>
		</div>
		<ul>
			{#each errors as p, i (i)}
				<li><CircleX size={15} strokeWidth={2} /><span><a href={editorHref(p)} title="Open in the config editor"><code>{where(p)}</code></a>{p.message}</span></li>
			{/each}
		</ul>
	</section>
{/if}

{#if warnings.length}
	<details class="box warn">
		<summary>
			<TriangleAlert size={17} strokeWidth={1.75} />
			<span>{plural(warnings.length, 'thing')} in the config worth a look</span>
			<span class="chev"><ChevronRight size={16} strokeWidth={2} /></span>
		</summary>
		<ul>
			{#each warnings as p, i (i)}
				<li><TriangleAlert size={15} strokeWidth={2} /><span><a href={editorHref(p)} title="Open in the config editor"><code>{where(p)}</code></a>{p.message}</span></li>
			{/each}
		</ul>
	</details>
{/if}

<style>
	.box {
		border: 1px solid;
		border-radius: var(--r-lg);
		padding: 14px var(--s4);
		margin-top: var(--s4);
	}
	.error {
		background: var(--down-bg);
		border-color: var(--down-line);
	}
	.warn {
		background: var(--warn-bg);
		border-color: var(--warn-line);
	}
	.h {
		display: flex;
		gap: var(--s3);
		align-items: flex-start;
	}
	.error .h > :global(.lucide) {
		color: var(--down);
		margin-top: 2px;
	}
	h2 {
		margin: 0;
		font-size: var(--t-lg);
		font-weight: 600;
	}
	.h p {
		margin: 2px 0 0;
		font-size: var(--t-md);
		color: var(--text-2);
	}
	ul {
		list-style: none;
		margin: var(--s3) 0 0;
		padding: 0;
		display: grid;
		gap: var(--s2);
	}
	li {
		display: flex;
		gap: var(--s2);
		align-items: flex-start;
		font-size: var(--t-md);
		line-height: 1.45;
	}
	li > :global(.lucide) {
		margin-top: 3px;
		flex: none;
	}
	.error li > :global(.lucide) {
		color: var(--down);
	}
	.warn li > :global(.lucide),
	summary > :global(.lucide) {
		color: var(--warn);
	}
	code {
		display: block;
		font: 600 var(--t-sm) var(--mono);
		color: var(--text-2);
		margin-bottom: 1px;
	}
	a {
		display: block;
		width: fit-content;
		text-decoration: underline;
		text-decoration-color: var(--line-2);
		text-underline-offset: 3px;
	}
	a:hover {
		text-decoration-color: var(--accent);
	}
	a:hover code {
		color: var(--text);
	}
	summary {
		display: flex;
		align-items: center;
		gap: var(--s2);
		cursor: pointer;
		list-style: none;
		font-size: var(--t-md);
		font-weight: 600;
	}
	summary::-webkit-details-marker {
		display: none;
	}
	.chev {
		margin-left: auto;
		display: inline-flex;
		color: var(--muted);
	}
	details[open] .chev :global(.lucide) {
		transform: rotate(90deg);
	}
	summary:hover .chev :global(.lucide) {
		color: var(--text);
	}
</style>
