<script lang="ts">
	import { onMount } from 'svelte';
	import { FileCode, Lock, Radar, RotateCw, Search, ServerOff, Tag } from '@lucide/svelte';
	import Mark from '#lib/components/Mark.svelte';
	import ServerStatus from '#lib/components/ServerStatus.svelte';
	import ThemeSwitch from '#lib/components/ThemeSwitch.svelte';
	import { ApiError, getHealth } from '#lib/api.ts';

	type Conn =
		| { state: 'checking' }
		| { state: 'online'; version: string }
		| { state: 'offline'; detail: string };

	let conn = $state<Conn>({ state: 'checking' });
	let retrying = $state(false);
	let retryIn = $state(0);
	let lastVersion = $state<string>();
	let timer: ReturnType<typeof setTimeout> | undefined;

	// Offline: retry soon, backing off to 30 s. Online: re-check every 30 s.
	let failures = 0;

	/** What to tell the person, by what went wrong. The heading already says we can't reach the server. */
	function explain(e: unknown): string {
		if (!(e instanceof ApiError)) return 'Something unexpected went wrong.';
		switch (e.kind) {
			case 'offline':
				return 'Is the Yavka container running? Yavka keeps trying on its own.';
			case 'timeout':
				return `${e.message} The server may be busy or starting up.`;
			case 'http':
				return `${e.message} A reverse proxy in front of Yavka may be refusing the request.`;
			default:
				return `${e.message} Check that this address points at Yavka.`;
		}
	}

	async function check() {
		clearTimeout(timer);
		// The skeleton is only for the very first load; later checks keep the screen steady.
		retrying = conn.state === 'offline';
		try {
			const h = await getHealth();
			conn = { state: 'online', version: h.version };
			lastVersion = h.version;
			failures = 0;
			schedule(30);
		} catch (e) {
			conn = { state: 'offline', detail: explain(e) };
			failures++;
			schedule(Math.min(30, 2 ** failures));
		} finally {
			retrying = false;
		}
	}

	function schedule(seconds: number) {
		retryIn = seconds;
		const tick = () => {
			retryIn--;
			if (retryIn <= 0) check();
			else timer = setTimeout(tick, 1000);
		};
		timer = setTimeout(tick, 1000);
	}

	onMount(() => {
		check();
		return () => clearTimeout(timer);
	});

	const version = $derived(conn.state === 'online' ? conn.version : lastVersion);
</script>

<svelte:head>
	<title>{conn.state === 'offline' ? 'Offline · Yavka' : 'Yavka'}</title>
</svelte:head>

<div class="wrap">
	<header>
		<a class="brand" href="/" aria-label="Yavka home">
			<Mark />
			<b>YAVKA</b>
		</a>

		<label class="search" title="Add services first, then search them here">
			<Search size={18} strokeWidth={1.75} />
			<input type="search" placeholder="Search services, hosts, groups" disabled aria-label="Search services" />
			<kbd aria-hidden="true">/</kbd>
		</label>

		<div class="hright">
			<ServerStatus state={conn.state} {version} />
			<ThemeSwitch />
		</div>
	</header>

	<main>
		{#if conn.state === 'checking'}
			<section class="state" aria-busy="true" aria-label="Connecting to the server">
				<div class="sk sk-ico"></div>
				<div class="sk sk-title"></div>
				<div class="sk sk-line"></div>
				<div class="sk sk-line short"></div>
			</section>
		{:else if conn.state === 'offline'}
			<section class="state error" aria-labelledby="off-h">
				<div class="ico down"><ServerOff size={26} strokeWidth={1.75} /></div>
				<h1 id="off-h">Can't reach the Yavka server</h1>
				<p class="lede">{conn.detail}</p>
				<div class="row">
					<button class="btn retry" class:spin={retrying} type="button" onclick={check} disabled={retrying}>
						<RotateCw size={16} strokeWidth={2} />
						{retrying ? 'Trying…' : 'Try again'}
					</button>
					<span class="hint">{retrying ? 'Checking now' : `Next try in ${retryIn} s`}</span>
				</div>
			</section>
		{:else}
			<section class="state" aria-labelledby="empty-h">
				<div class="ico"><Radar size={26} strokeWidth={1.75} /></div>
				<p class="eyebrow">Yavka is running</p>
				<h1 id="empty-h">No services yet</h1>
				<p class="lede">Services will show up here with their live status, response time and history.</p>

				<ol class="steps" aria-label="How services get here">
					<li>
						<span class="sico"><FileCode size={18} strokeWidth={1.75} /></span>
						<div>
							<b>List them in <code>yavka.yaml</code></b>
							<span>One file in your data folder. Works well in git.</span>
						</div>
					</li>
					<li>
						<span class="sico"><Tag size={18} strokeWidth={1.75} /></span>
						<div>
							<b>Or label your containers</b>
							<span>Yavka finds Docker containers with <code>yavka.*</code> labels.</span>
						</div>
					</li>
					<li>
						<span class="sico"><Lock size={18} strokeWidth={1.75} /></span>
						<div>
							<b>Sign in as admin</b>
							<span>Your lab stays private. API keys never reach the browser.</span>
						</div>
					</li>
				</ol>
				<p class="soon">Config support, sign-in and Docker discovery arrive in the next builds.</p>
			</section>
		{/if}
	</main>

	<footer>
		<span>Yavka {version ?? ''}</span>
		<span class="r"><Lock size={15} strokeWidth={1.75} />API keys stay on the server</span>
	</footer>
</div>

<style>
	.wrap {
		max-width: 1360px;
		min-height: 100vh;
		margin: 0 auto;
		padding: var(--s5) var(--s6) var(--s6);
		display: flex;
		flex-direction: column;
	}

	/* ---------- header ---------- */
	header {
		display: flex;
		align-items: center;
		gap: var(--s5);
		padding-bottom: 20px;
		border-bottom: 1px solid var(--line);
	}
	.brand {
		display: flex;
		align-items: center;
		gap: var(--s3);
		text-decoration: none;
		border-radius: var(--r-md);
	}
	.brand b {
		font-weight: 700;
		font-size: var(--t-base);
		letter-spacing: 0.2em;
	}
	.brand:hover :global(.mark) {
		transform: rotate(-20deg);
	}
	.search {
		flex: 1;
		max-width: 460px;
		margin: 0 auto;
		position: relative;
		color: var(--faint);
	}
	.search :global(.lucide) {
		position: absolute;
		left: 13px;
		top: 50%;
		translate: 0 -50%;
	}
	.search input {
		width: 100%;
		height: 42px;
		background: var(--tile);
		border: 1px solid var(--line-2);
		border-radius: var(--r-md);
		color: var(--text);
		font: var(--t-base) var(--sans);
		padding: 0 48px 0 40px;
		outline: none;
	}
	.search input::placeholder {
		color: var(--faint);
	}
	.search input:disabled {
		cursor: not-allowed;
		border-color: var(--line);
	}
	.search kbd {
		position: absolute;
		right: 10px;
		top: 50%;
		translate: 0 -50%;
		opacity: 0.7;
	}
	.hright {
		display: flex;
		align-items: center;
		gap: var(--s4);
	}

	/* ---------- states ---------- */
	main {
		flex: 1;
		display: grid;
		place-items: center;
		padding: var(--s7) 0;
	}
	.state {
		width: 100%;
		max-width: 620px;
		display: flex;
		flex-direction: column;
		align-items: flex-start;
	}
	.ico {
		width: 52px;
		height: 52px;
		display: grid;
		place-items: center;
		border-radius: var(--r-lg);
		background: var(--raise);
		border: 1px solid var(--accent-line);
		color: var(--accent);
		margin-bottom: var(--s4);
	}
	.ico.down {
		border-color: var(--down-line);
		color: var(--down);
		background: var(--down-bg);
	}
	.state:hover .ico :global(.lucide) {
		transform: scale(1.08) rotate(-8deg);
	}
	.eyebrow {
		margin: 0;
		font-size: var(--t-md);
		color: var(--ok);
	}
	h1 {
		margin: var(--s1) 0 var(--s2);
		font-size: var(--t-3xl);
		line-height: 1.15;
		font-weight: 600;
		letter-spacing: -0.01em;
	}
	.lede {
		margin: 0;
		font-size: var(--t-xl);
		color: var(--text-2);
	}
	code {
		font-family: var(--mono);
		font-size: 0.92em;
		color: var(--second);
	}

	.steps {
		list-style: none;
		margin: var(--s5) 0 0;
		padding: 0;
		width: 100%;
		display: grid;
		gap: var(--s2);
	}
	.steps li {
		display: flex;
		gap: var(--s3);
		align-items: flex-start;
		padding: 14px var(--s4);
		background: var(--tile);
		border: 1px solid var(--line);
		border-radius: var(--r-lg);
		transition:
			background var(--fast),
			border-color var(--fast);
	}
	.steps li:hover {
		background: var(--hover);
		border-color: var(--line-2);
	}
	.steps li:hover :global(.lucide) {
		transform: translateY(-2px);
		color: var(--accent);
	}
	.sico {
		color: var(--muted);
		padding-top: 2px;
	}
	.steps b {
		display: block;
		font-weight: 600;
		font-size: var(--t-base);
	}
	.steps span {
		display: block;
		font-size: var(--t-md);
		color: var(--muted);
	}
	.soon {
		margin: var(--s4) 0 0;
		font-size: var(--t-sm);
		color: var(--faint);
	}

	.row {
		display: flex;
		align-items: center;
		gap: var(--s4);
		margin-top: var(--s5);
		flex-wrap: wrap;
	}
	.btn {
		display: inline-flex;
		align-items: center;
		gap: var(--s2);
		height: 40px;
		padding: 0 var(--s4);
		border-radius: var(--r-md);
		border: 1px solid var(--line-2);
		background: var(--raise);
		font-weight: 600;
		font-size: var(--t-md);
		cursor: pointer;
		transition:
			border-color var(--fast),
			background var(--fast);
	}
	.btn:hover {
		border-color: var(--text-2);
		background: var(--hover);
	}
	.btn.retry:hover :global(.lucide) {
		transform: rotate(180deg);
	}
	.btn:disabled {
		cursor: progress;
		color: var(--muted);
	}
	.btn.spin :global(.lucide) {
		animation: spin 0.8s linear infinite;
	}
	@keyframes spin {
		to {
			transform: rotate(360deg);
		}
	}
	.hint {
		font-size: var(--t-sm);
		color: var(--faint);
	}

	/* loading skeleton: same shape as the content, so nothing jumps */
	.sk {
		background: linear-gradient(90deg, var(--tile), var(--hover), var(--tile));
		background-size: 200% 100%;
		border-radius: var(--r-md);
		animation: shimmer 1.4s linear infinite;
	}
	.sk-ico {
		width: 52px;
		height: 52px;
		margin-bottom: var(--s4);
	}
	.sk-title {
		width: 60%;
		height: 40px;
		margin-bottom: var(--s3);
	}
	.sk-line {
		width: 90%;
		height: 18px;
		margin-bottom: var(--s2);
	}
	.sk-line.short {
		width: 55%;
	}
	@keyframes shimmer {
		to {
			background-position: -200% 0;
		}
	}

	/* ---------- footer ---------- */
	footer {
		display: flex;
		flex-wrap: wrap;
		gap: var(--s4);
		padding-top: 18px;
		border-top: 1px solid var(--line);
		font-size: var(--t-md);
		color: var(--muted);
	}
	footer span {
		display: inline-flex;
		align-items: center;
		gap: 7px;
	}
	footer .r {
		margin-left: auto;
	}
	footer :global(.lucide) {
		color: var(--faint);
	}

	/* ---------- phone ---------- */
	@media (max-width: 760px) {
		.wrap {
			padding: var(--s4);
		}
		header {
			flex-wrap: wrap;
			gap: var(--s3);
		}
		.search {
			order: 3;
			flex-basis: 100%;
			max-width: none;
		}
		.hright {
			margin-left: auto;
			gap: var(--s3);
		}
		h1 {
			font-size: 29px;
		}
		.lede {
			font-size: var(--t-lg);
		}
		main {
			place-items: start;
			padding: var(--s6) 0;
		}
		footer .r {
			margin-left: 0;
		}
	}
</style>
