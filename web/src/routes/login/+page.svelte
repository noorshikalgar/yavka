<script lang="ts">
	import { onMount } from 'svelte';
	import { LoaderCircle } from '@lucide/svelte';
	import { goto, invalidate } from '$app/navigation';
	import { page } from '$app/state';
	import AuthShell from '#lib/components/AuthShell.svelte';
	import Alert from '#lib/components/Alert.svelte';
	import PasswordInput from '#lib/components/PasswordInput.svelte';
	import { ApiError, auth } from '#lib/api.ts';
	import { safeNext } from '#lib/session.ts';

	let { data } = $props();

	let username = $state('');
	let password = $state('');
	let busy = $state(false);
	let error = $state('');
	let waitFor = $state(0);
	let userEl = $state<HTMLInputElement>();
	let passEl = $state<HTMLInputElement>();
	let timer: ReturnType<typeof setInterval> | undefined;

	onMount(() => () => clearInterval(timer));

	function countdown(seconds: number) {
		waitFor = seconds;
		clearInterval(timer);
		timer = setInterval(() => {
			waitFor--;
			if (waitFor <= 0) {
				clearInterval(timer);
				error = '';
			}
		}, 1000);
	}

	async function submit(e: SubmitEvent) {
		e.preventDefault();
		error = '';
		if (!username.trim()) return userEl?.focus();
		if (!password) return passEl?.focus();
		busy = true;
		try {
			await auth.login({ username, password });
			await invalidate('yavka:session');
			await goto(safeNext(page.url.searchParams.get('next')), { replaceState: true });
		} catch (err) {
			const ae = err instanceof ApiError ? err : null;
			if (ae?.status === 429) {
				error = 'Too many attempts. Wait a moment, then try again.';
				countdown(ae.retryAfter ?? 30);
			} else {
				error = ae?.message ?? 'Something went wrong.';
				password = '';
				passEl?.focus();
			}
		} finally {
			busy = false;
		}
	}
</script>

<svelte:head><title>Sign in · Yavka</title></svelte:head>

<AuthShell title="Sign in" lede="Your lab is private. Sign in to see it." version={data.entry.kind === 'login' ? data.entry.version : undefined}>
	<form onsubmit={submit} novalidate>
		<div class="field">
			<label class="label" for="username">Username</label>
			<!-- svelte-ignore a11y_autofocus: the only task on this page; SvelteKit keeps it after navigation -->
			<input
				autofocus
				bind:this={userEl}
				bind:value={username}
				id="username"
				class="input"
				autocomplete="username"
				autocapitalize="off"
				spellcheck="false"
				maxlength="64"
				aria-invalid={!!error && waitFor === 0}
			/>
		</div>
		<div class="field">
			<label class="label" for="password">Password</label>
			<PasswordInput bind:value={password} bind:inputEl={passEl} id="password" invalid={!!error && waitFor === 0} />
		</div>

		{#if error}
			<Alert kind={waitFor > 0 ? 'warn' : 'error'}>
				{error}{#if waitFor > 0}<br /><span class="mono">{waitFor} s</span> left{/if}
			</Alert>
		{/if}

		<button class="btn btn-primary wide" type="submit" disabled={busy || waitFor > 0}>
			{#if busy}<LoaderCircle class="spin" size={18} strokeWidth={2} />Signing in…{:else}Sign in{/if}
		</button>
	</form>
	<p class="forgot">Forgot the password? It can be reset from the server's command line; see the README.</p>
</AuthShell>

<style>
	form {
		display: flex;
		flex-direction: column;
		gap: 18px;
	}
	.forgot {
		margin: var(--s4) 0 0;
		font-size: var(--t-sm);
		color: var(--muted);
	}
</style>
