<script lang="ts">
	import { CircleCheck, CircleX, Info, TriangleAlert } from '@lucide/svelte';
	import type { Snippet } from 'svelte';

	let { kind = 'error', children }: { kind?: 'error' | 'warn' | 'ok' | 'info'; children: Snippet } = $props();
	const Icon = $derived({ error: CircleX, warn: TriangleAlert, ok: CircleCheck, info: Info }[kind]);
</script>

<div class="alert {kind}" role={kind === 'error' || kind === 'warn' ? 'alert' : 'status'}>
	<Icon size={18} strokeWidth={1.75} />
	<div>{@render children()}</div>
</div>

<style>
	.alert {
		display: flex;
		gap: 10px;
		align-items: flex-start;
		padding: 10px 12px;
		border-radius: var(--r-md);
		border: 1px solid;
		font-size: var(--t-md);
		line-height: 1.45;
		color: var(--text);
	}
	.alert :global(.lucide) {
		margin-top: 1px;
	}
	.error {
		background: var(--down-bg);
		border-color: var(--down-line);
	}
	.error :global(.lucide) {
		color: var(--down);
	}
	.warn {
		background: var(--warn-bg);
		border-color: var(--warn-line);
	}
	.warn :global(.lucide) {
		color: var(--warn);
	}
	.ok {
		background: var(--ok-bg);
		border-color: color-mix(in srgb, var(--ok) 45%, transparent);
	}
	.ok :global(.lucide) {
		color: var(--ok);
	}
	.info {
		background: var(--raise);
		border-color: var(--line-2);
	}
	.info :global(.lucide) {
		color: var(--muted);
	}
</style>
