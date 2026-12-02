<script lang="ts">
	// Change password, in a modal so the dashboard stays where it was.
	import { CircleCheck, Circle, LoaderCircle, X } from '@lucide/svelte';
	import Alert from './Alert.svelte';
	import PasswordInput from './PasswordInput.svelte';
	import { ApiError, auth } from '#lib/api.ts';
	import { passwordOk, passwordRules } from '#lib/password.ts';

	let { open = $bindable(false), username, onclose }: { open?: boolean; username: string; onclose?: () => void } =
		$props();

	let dialog = $state<HTMLDialogElement>();
	let current = $state('');
	let next = $state('');
	let busy = $state(false);
	let error = $state('');
	let done = $state('');
	let tried = $state(false);
	let curEl = $state<HTMLInputElement>();
	let nextEl = $state<HTMLInputElement>();

	const rules = $derived(passwordRules(next, username));

	$effect(() => {
		if (!dialog) return;
		if (open && !dialog.open) {
			current = next = error = done = '';
			tried = false;
			dialog.showModal();
			curEl?.focus();
		} else if (!open && dialog.open) {
			dialog.close();
		}
	});

	function onDialogClose() {
		open = false;
		onclose?.();
	}

	async function submit(e: SubmitEvent) {
		e.preventDefault();
		tried = true;
		error = '';
		if (!current) return curEl?.focus();
		if (!passwordOk(next, username)) return nextEl?.focus();
		if (next === current) {
			error = 'The new password is the same as the current one.';
			return nextEl?.focus();
		}
		busy = true;
		try {
			const r = await auth.changePassword({ current_password: current, new_password: next });
			const n = r.other_sessions_ended;
			done = n === 0 ? 'Password changed.' : `Password changed. ${n} other ${n === 1 ? 'session was' : 'sessions were'} signed out.`;
		} catch (err) {
			error = err instanceof ApiError ? err.message : 'Something went wrong.';
			if (err instanceof ApiError && err.message.includes('current password')) curEl?.select();
		} finally {
			busy = false;
		}
	}
</script>

<dialog bind:this={dialog} onclose={onDialogClose} aria-labelledby="pw-title">
	<div class="head">
		<h2 id="pw-title">Change password</h2>
		<button class="x" type="button" onclick={() => (open = false)} aria-label="Close"><X size={18} strokeWidth={1.75} /></button>
	</div>

	{#if done}
		<Alert kind="ok">{done}</Alert>
		<div class="actions">
			<button class="btn btn-primary" type="button" onclick={() => (open = false)}>Done</button>
		</div>
	{:else}
		<form onsubmit={submit} novalidate>
			<div class="field">
				<label class="label" for="pw-current">Current password</label>
				<PasswordInput bind:value={current} bind:inputEl={curEl} id="pw-current" />
			</div>
			<div class="field">
				<label class="label" for="pw-new">New password</label>
				<PasswordInput
					bind:value={next}
					bind:inputEl={nextEl}
					id="pw-new"
					autocomplete="new-password"
					invalid={tried && !passwordOk(next, username)}
					describedby="pw-new-rules"
				/>
				<ul class="rules" id="pw-new-rules" aria-label="Password rules">
					{#each rules as r (r.id)}
						<li class:ok={r.ok} class:bad={tried && !r.ok}>
							{#if r.ok}<CircleCheck size={14} strokeWidth={2} />{:else}<Circle size={14} strokeWidth={2} />{/if}
							{r.label}
						</li>
					{/each}
				</ul>
			</div>
			<p class="hint">Your other sessions will be signed out. This one stays signed in.</p>
			{#if error}<Alert>{error}</Alert>{/if}
			<div class="actions">
				<button class="btn" type="button" onclick={() => (open = false)}>Cancel</button>
				<button class="btn btn-primary" type="submit" disabled={busy}>
					{#if busy}<LoaderCircle class="spin" size={18} strokeWidth={2} />Saving…{:else}Change password{/if}
				</button>
			</div>
		</form>
	{/if}
</dialog>

<style>
	dialog {
		width: min(440px, calc(100vw - 32px));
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
		margin-bottom: var(--s4);
	}
	h2 {
		margin: 0;
		font-size: 20px;
		font-weight: 600;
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
	form {
		display: flex;
		flex-direction: column;
		gap: 16px;
	}
	.hint {
		margin: 0;
	}
	.actions {
		display: flex;
		justify-content: flex-end;
		gap: var(--s2);
		margin-top: var(--s2);
	}
	.rules {
		list-style: none;
		margin: 2px 0 0;
		padding: 0;
		display: grid;
		gap: 3px;
	}
	.rules li {
		display: flex;
		align-items: center;
		gap: 7px;
		font-size: var(--t-sm);
		color: var(--muted);
	}
	.rules li.ok {
		color: var(--ok);
	}
	.rules li.bad {
		color: var(--down);
	}
</style>
