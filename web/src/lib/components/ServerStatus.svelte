<script lang="ts">
	// The small connection indicator in the header. Status is shown with a
	// shape, a word and a colour, never colour alone.
	import { Unplug } from '@lucide/svelte';

	let { state, version, label }: { state: 'checking' | 'online' | 'offline'; version?: string; label?: string } = $props();
</script>

<span class="status {state}" role="status" title={state === 'online' ? `Connected to Yavka ${version}` : undefined}>
	{#if state === 'offline'}
		<Unplug size={15} strokeWidth={1.75} />
		<span>Offline</span>
	{:else}
		<span class="dot" aria-hidden="true"></span>
		<span>{label ?? (state === 'online' ? 'Live' : 'Connecting')}</span>
	{/if}
</span>

<style>
	.status {
		display: inline-flex;
		align-items: center;
		gap: 7px;
		font-size: var(--t-md);
		color: var(--muted);
		white-space: nowrap;
	}
	.dot {
		width: 8px;
		height: 8px;
		border-radius: 50%;
		background: var(--faint);
	}
	.online .dot {
		background: var(--ok);
		animation: live 2s ease-out infinite;
	}
	.checking .dot {
		animation: blink 1s ease-in-out infinite;
	}
	.offline {
		color: var(--down);
	}
	@keyframes live {
		0% {
			box-shadow: 0 0 0 0 color-mix(in srgb, var(--ok) 55%, transparent);
		}
		100% {
			box-shadow: 0 0 0 8px transparent;
		}
	}
	@keyframes blink {
		50% {
			opacity: 0.3;
		}
	}
</style>
