<script lang="ts">
	// A password field with show/hide and a Caps Lock warning.
	import { Eye, EyeOff, TriangleAlert } from '@lucide/svelte';

	let {
		value = $bindable(''),
		id,
		autocomplete = 'current-password',
		invalid = false,
		describedby,
		inputEl = $bindable()
	}: {
		value?: string;
		id: string;
		autocomplete?: 'current-password' | 'new-password';
		invalid?: boolean;
		describedby?: string;
		inputEl?: HTMLInputElement;
	} = $props();

	let shown = $state(false);
	let caps = $state(false);

	function keys(e: KeyboardEvent) {
		caps = e.getModifierState?.('CapsLock') ?? false;
	}
</script>

<div class="pw">
	<input
		bind:this={inputEl}
		bind:value
		{id}
		class="input"
		type={shown ? 'text' : 'password'}
		{autocomplete}
		autocapitalize="off"
		spellcheck="false"
		aria-invalid={invalid}
		aria-describedby={describedby}
		onkeydown={keys}
		onkeyup={keys}
		onblur={() => (caps = false)}
		required
	/>
	<button
		type="button"
		class="eye"
		onclick={() => (shown = !shown)}
		aria-label={shown ? 'Hide password' : 'Show password'}
		aria-pressed={shown}
		title={shown ? 'Hide password' : 'Show password'}
	>
		{#if shown}<EyeOff size={18} strokeWidth={1.75} />{:else}<Eye size={18} strokeWidth={1.75} />{/if}
	</button>
</div>
{#if caps}
	<p class="caps" role="status"><TriangleAlert size={14} strokeWidth={2} />Caps Lock is on</p>
{/if}

<style>
	.pw {
		position: relative;
	}
	.pw .input {
		padding-right: 48px;
	}
	.eye {
		position: absolute;
		right: 4px;
		top: 4px;
		width: 36px;
		height: 36px;
		display: grid;
		place-items: center;
		border: 0;
		border-radius: var(--r-sm);
		background: none;
		color: var(--muted);
		cursor: pointer;
	}
	.eye:hover {
		color: var(--text);
		background: var(--hover);
	}
	.eye:hover :global(.lucide) {
		transform: scale(1.12);
	}
	.caps {
		display: flex;
		align-items: center;
		gap: 6px;
		margin: 0;
		font-size: var(--t-sm);
		color: var(--warn);
	}
</style>
