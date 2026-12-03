<script lang="ts">
	// The account button in the header: who is signed in, change password, sign out.
	import { ChevronDown, FileCode, KeyRound, LogOut, UserRound } from '@lucide/svelte';
	import { goto, invalidate } from '$app/navigation';
	import { auth, type Me } from '#lib/api.ts';
	import PasswordDialog from './PasswordDialog.svelte';

	let { me }: { me: Me } = $props();

	let open = $state(false);
	let dialogOpen = $state(false);
	let signingOut = $state(false);
	let root = $state<HTMLDivElement>();
	let button = $state<HTMLButtonElement>();

	function close(focusButton = false) {
		open = false;
		if (focusButton) button?.focus();
	}

	function onWindowClick(e: MouseEvent) {
		if (open && root && !root.contains(e.target as Node)) close();
	}

	function onKey(e: KeyboardEvent) {
		if (!open) return;
		if (e.key === 'Escape') {
			e.preventDefault();
			close(true);
		}
		if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
			e.preventDefault();
			const items = [...(root?.querySelectorAll<HTMLButtonElement>('[role="menuitem"]') ?? [])];
			const i = items.indexOf(document.activeElement as HTMLButtonElement);
			const next = e.key === 'ArrowDown' ? (i + 1) % items.length : (i - 1 + items.length) % items.length;
			items[next]?.focus();
		}
	}

	async function toggle() {
		open = !open;
		if (open) {
			await Promise.resolve();
			root?.querySelector<HTMLButtonElement>('[role="menuitem"]')?.focus();
		}
	}

	async function signOut() {
		signingOut = true;
		try {
			await auth.logout();
		} catch {
			/* the cookie is cleared or already gone; either way, go to sign-in */
		}
		await invalidate('yavka:session');
		await goto('/login', { replaceState: true });
	}
</script>

<svelte:window onclick={onWindowClick} onkeydown={onKey} />

<div class="acct" bind:this={root}>
	<button
		bind:this={button}
		class="who"
		type="button"
		onclick={toggle}
		aria-haspopup="menu"
		aria-expanded={open}
		aria-label="Account: {me.username}"
	>
		<UserRound size={18} strokeWidth={1.75} />
		<span class="name">{me.username}</span>
		<ChevronDown size={15} strokeWidth={2} />
	</button>

	{#if open}
		<div class="menu" role="menu" aria-label="Account">
			<p class="head">Signed in as <b>{me.username}</b>{#if me.is_admin}<span class="role">admin</span>{/if}</p>
			{#if me.is_admin}
				<button
					role="menuitem"
					type="button"
					onclick={() => {
						close();
						goto('/config');
					}}
				>
					<FileCode size={16} strokeWidth={1.75} />Edit the config
				</button>
			{/if}
			<button
				role="menuitem"
				type="button"
				onclick={() => {
					close();
					dialogOpen = true;
				}}
			>
				<KeyRound size={16} strokeWidth={1.75} />Change password
			</button>
			<button role="menuitem" type="button" onclick={signOut} disabled={signingOut}>
				<LogOut size={16} strokeWidth={1.75} />{signingOut ? 'Signing out…' : 'Sign out'}
			</button>
		</div>
	{/if}
</div>

<PasswordDialog bind:open={dialogOpen} username={me.username} onclose={() => button?.focus()} />

<style>
	.acct {
		position: relative;
	}
	.who {
		display: inline-flex;
		align-items: center;
		gap: 7px;
		height: 36px;
		padding: 0 10px;
		border-radius: var(--r-md);
		border: 1px solid var(--line);
		background: none;
		color: var(--text-2);
		font-size: var(--t-md);
		cursor: pointer;
		max-width: 200px;
	}
	.who:hover,
	.who[aria-expanded='true'] {
		color: var(--text);
		border-color: var(--line-2);
		background: var(--hover);
	}
	.who:hover :global(.lucide:first-child) {
		transform: translateY(-1px);
	}
	.who[aria-expanded='true'] :global(.lucide:last-child) {
		transform: rotate(180deg);
	}
	.name {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.menu {
		position: absolute;
		right: 0;
		top: calc(100% + 6px);
		z-index: 30;
		min-width: 230px;
		padding: 6px;
		background: var(--raise);
		border: 1px solid var(--line-2);
		border-radius: var(--r-lg);
		box-shadow: 0 12px 32px rgba(0, 0, 0, 0.5);
		animation: drop var(--fast) var(--ease);
	}
	@keyframes drop {
		from {
			opacity: 0;
			transform: translateY(-4px);
		}
	}
	.head {
		margin: 0;
		padding: 8px 10px 10px;
		font-size: var(--t-sm);
		color: var(--muted);
		border-bottom: 1px solid var(--line);
		margin-bottom: 4px;
	}
	.head b {
		color: var(--text);
		font-weight: 600;
	}
	.role {
		margin-left: 6px;
		padding: 0 6px;
		border-radius: 999px;
		background: var(--accent-bg);
		color: var(--accent);
		font-size: var(--t-xs);
	}
	[role='menuitem'] {
		display: flex;
		align-items: center;
		gap: 10px;
		width: 100%;
		height: 38px;
		padding: 0 10px;
		border: 0;
		border-radius: var(--r-md);
		background: none;
		color: var(--text);
		font-size: var(--t-md);
		text-align: left;
		cursor: pointer;
	}
	[role='menuitem'] :global(.lucide) {
		color: var(--muted);
	}
	[role='menuitem']:hover,
	[role='menuitem']:focus-visible {
		background: var(--hover);
		outline: none;
	}
	[role='menuitem']:hover :global(.lucide) {
		color: var(--accent);
		transform: translateX(2px);
	}
	@media (max-width: 560px) {
		.name {
			display: none;
		}
	}
</style>
