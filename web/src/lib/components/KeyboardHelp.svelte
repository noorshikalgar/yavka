<script lang="ts">
	// The keyboard shortcuts, opened with `?` or from the footer.
	import { Keyboard, X } from '@lucide/svelte';
	import { SHORTCUTS } from '#lib/keys.ts';

	let { open = $bindable(false) }: { open?: boolean } = $props();
	let dialog = $state<HTMLDialogElement>();

	$effect(() => {
		if (!dialog) return;
		if (open && !dialog.open) dialog.showModal();
		else if (!open && dialog.open) dialog.close();
	});
</script>

<dialog bind:this={dialog} onclose={() => (open = false)} aria-labelledby="kb-title">
	<div class="head">
		<h2 id="kb-title"><Keyboard size={20} strokeWidth={1.75} />Keyboard shortcuts</h2>
		<button class="x" type="button" onclick={() => (open = false)} aria-label="Close"><X size={18} strokeWidth={1.75} /></button>
	</div>
	<dl>
		{#each SHORTCUTS as s (s.what)}
			<div class="row">
				<dt>
					{#each s.keys as k, i (i)}{#if k === '…'}<span class="dots">to</span>{:else}<kbd>{k}</kbd>{/if}{/each}
				</dt>
				<dd>{s.what}</dd>
			</div>
		{/each}
	</dl>
	<p class="foot">Shortcuts are off while you type in a field.</p>
</dialog>

<style>
	dialog {
		width: min(480px, calc(100vw - 32px));
		padding: var(--s5);
		background: var(--tile);
		color: var(--text);
		border: 1px solid var(--line-2);
		border-radius: var(--r-lg);
		box-shadow: 0 24px 64px rgba(0, 0, 0, 0.6);
	}
	dialog[open] {
		animation: pop var(--fast) var(--ease);
	}
	dialog::backdrop {
		background: rgba(0, 0, 0, 0.65);
	}
	@keyframes pop {
		from {
			opacity: 0;
			transform: translateY(6px) scale(0.98);
		}
	}
	.head {
		display: flex;
		align-items: center;
		justify-content: space-between;
		margin-bottom: var(--s3);
	}
	h2 {
		display: flex;
		align-items: center;
		gap: 10px;
		margin: 0;
		font-size: 20px;
		font-weight: 600;
	}
	h2 :global(.lucide) {
		color: var(--accent);
	}
	.x {
		width: 36px;
		height: 36px;
		display: grid;
		place-items: center;
		border-radius: var(--r-md);
		border: 1px solid transparent;
		background: none;
		color: var(--muted);
		cursor: pointer;
	}
	.x:hover {
		color: var(--text);
		border-color: var(--line-2);
	}
	.x:hover :global(.lucide) {
		transform: rotate(90deg);
	}
	dl {
		margin: 0;
	}
	.row {
		display: grid;
		grid-template-columns: 130px 1fr;
		gap: var(--s3);
		align-items: center;
		padding: 9px 0;
		border-bottom: 1px solid var(--line);
	}
	.row:last-child {
		border-bottom: 0;
	}
	dt {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 4px;
	}
	dd {
		margin: 0;
		font-size: var(--t-md);
		color: var(--text-2);
	}
	kbd {
		min-width: 26px;
		height: 26px;
		padding: 0 7px;
		display: inline-grid;
		place-items: center;
		font: 600 var(--t-sm) var(--mono);
		color: var(--text);
		background: var(--raise);
		border: 1px solid var(--line-2);
		border-bottom-width: 2px;
		border-radius: var(--r-sm);
	}
	.dots {
		font-size: var(--t-sm);
		color: var(--faint);
	}
	.foot {
		margin: var(--s3) 0 0;
		font-size: var(--t-sm);
		color: var(--muted);
	}
</style>
