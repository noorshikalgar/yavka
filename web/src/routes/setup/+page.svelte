<script lang="ts">
	import { Check, CircleCheck, Circle, Copy, LoaderCircle, Terminal } from '@lucide/svelte';
	import { goto, invalidate } from '$app/navigation';
	import AuthShell from '#lib/components/AuthShell.svelte';
	import Alert from '#lib/components/Alert.svelte';
	import PasswordInput from '#lib/components/PasswordInput.svelte';
	import { ApiError, auth } from '#lib/api.ts';
	import { passwordOk, passwordRules } from '#lib/password.ts';

	let { data } = $props();

	let code = $state('');
	let username = $state('');
	let password = $state('');
	let busy = $state(false);
	let formError = $state('');
	let codeError = $state('');
	let userError = $state('');
	let triedSubmit = $state(false);
	let waitFor = $state(0);
	let copied = $state(false);
	let codeEl = $state<HTMLInputElement>();
	let userEl = $state<HTMLInputElement>();
	let passEl = $state<HTMLInputElement>();

	const rules = $derived(passwordRules(password, username));
	const canCopy = typeof navigator !== 'undefined' && !!navigator.clipboard && window.isSecureContext;

	const USER_RE = /^[a-z0-9][a-z0-9._-]{1,31}$/;

	async function copyCmd() {
		try {
			await navigator.clipboard.writeText('docker logs yavka');
			copied = true;
			setTimeout(() => (copied = false), 1600);
		} catch {
			/* clipboard refused: the command is on screen */
		}
	}

	function countdown(seconds: number) {
		waitFor = seconds;
		const t = setInterval(() => {
			waitFor--;
			if (waitFor <= 0) clearInterval(t);
		}, 1000);
	}

	async function submit(e: SubmitEvent) {
		e.preventDefault();
		triedSubmit = true;
		formError = codeError = userError = '';
		const u = username.trim().toLowerCase();
		if (code.replace(/[^a-z0-9]/gi, '').length < 8) {
			codeError = 'Enter the 8-character code from the log.';
			codeEl?.focus();
			return;
		}
		if (!USER_RE.test(u)) {
			userError = 'Use 2 to 32 letters, digits, dots, dashes or underscores, starting with a letter or digit.';
			userEl?.focus();
			return;
		}
		if (!passwordOk(password, u)) {
			passEl?.focus();
			return;
		}
		busy = true;
		try {
			await auth.setup({ setup_code: code, username: u, password });
			await invalidate('yavka:session');
			await goto('/', { replaceState: true });
		} catch (err) {
			const ae = err instanceof ApiError ? err : null;
			if (ae?.status === 403) {
				codeError = ae.message;
				codeEl?.select();
			} else if (ae?.status === 409) {
				await invalidate('yavka:session');
			} else if (ae?.status === 429) {
				formError = ae.message;
				countdown(ae.retryAfter ?? 30);
			} else {
				formError = ae?.message ?? 'Something went wrong.';
			}
		} finally {
			busy = false;
		}
	}
</script>

<svelte:head><title>Set up · Yavka</title></svelte:head>

<AuthShell
	title="Set up Yavka"
	lede="Create the admin account. Only someone who can read Yavka's log can do this."
	version={data.entry.kind === 'setup' ? data.entry.version : undefined}
>
	<div class="where">
		<Terminal size={16} strokeWidth={1.75} />
		<span>Find the setup code with</span>
		<code>docker logs yavka</code>
		{#if canCopy}
			<button type="button" class="copy" onclick={copyCmd} aria-label="Copy the command" title="Copy the command">
				{#if copied}<Check size={15} strokeWidth={2} />{:else}<Copy size={15} strokeWidth={1.75} />{/if}
			</button>
		{/if}
	</div>

	<form onsubmit={submit} novalidate>
		<div class="field">
			<label class="label" for="code">Setup code</label>
			<!-- svelte-ignore a11y_autofocus: the only task on this page; SvelteKit keeps it after navigation -->
			<input
				autofocus
				bind:this={codeEl}
				bind:value={code}
				id="code"
				class="input mono"
				placeholder="XXXX-XXXX"
				autocomplete="off"
				autocapitalize="characters"
				spellcheck="false"
				maxlength="40"
				aria-invalid={!!codeError}
				aria-describedby={codeError ? 'code-err' : undefined}
			/>
			{#if codeError}<p class="field-error" id="code-err">{codeError}</p>{/if}
		</div>

		<div class="field">
			<label class="label" for="username">Admin username</label>
			<input
				bind:this={userEl}
				bind:value={username}
				id="username"
				class="input"
				autocomplete="username"
				autocapitalize="off"
				spellcheck="false"
				maxlength="32"
				aria-invalid={!!userError}
				aria-describedby={userError ? 'user-err' : 'user-hint'}
			/>
			{#if userError}
				<p class="field-error" id="user-err">{userError}</p>
			{:else}
				<p class="hint" id="user-hint">Lower-case letters, digits, dots, dashes and underscores.</p>
			{/if}
		</div>

		<div class="field">
			<label class="label" for="password">Password</label>
			<PasswordInput
				bind:value={password}
				bind:inputEl={passEl}
				id="password"
				autocomplete="new-password"
				invalid={triedSubmit && !passwordOk(password, username)}
				describedby="pw-rules"
			/>
			<ul class="rules" id="pw-rules" aria-label="Password rules">
				{#each rules as r (r.id)}
					<li class:ok={r.ok} class:bad={triedSubmit && !r.ok}>
						{#if r.ok}<CircleCheck size={14} strokeWidth={2} />{:else}<Circle size={14} strokeWidth={2} />{/if}
						{r.label}
					</li>
				{/each}
			</ul>
		</div>

		{#if formError}
			<Alert>{formError}{#if waitFor > 0}&nbsp;({waitFor} s){/if}</Alert>
		{/if}

		<button class="btn btn-primary wide" type="submit" disabled={busy || waitFor > 0}>
			{#if busy}<LoaderCircle class="spin" size={18} strokeWidth={2} />Creating the admin…{:else}Create admin and sign in{/if}
		</button>
	</form>
</AuthShell>

<style>
	form {
		display: flex;
		flex-direction: column;
		gap: 18px;
	}
	.where {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 8px;
		padding: 10px 12px;
		margin-bottom: var(--s5);
		border: 1px dashed var(--line-2);
		border-radius: var(--r-md);
		font-size: var(--t-md);
		color: var(--text-2);
	}
	.where :global(.lucide) {
		color: var(--muted);
	}
	.where code {
		font-family: var(--mono);
		color: var(--second);
	}
	.copy {
		margin-left: auto;
		width: 30px;
		height: 30px;
		display: grid;
		place-items: center;
		border-radius: var(--r-sm);
		border: 1px solid var(--line);
		background: none;
		color: var(--muted);
		cursor: pointer;
	}
	.copy:hover {
		color: var(--text);
		border-color: var(--line-2);
	}
	.copy:hover :global(.lucide) {
		transform: translateY(-1px);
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
