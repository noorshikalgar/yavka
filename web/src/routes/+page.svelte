<script lang="ts">
	import { onMount } from 'svelte';
	import { FileCode, Lock, Radar, Search, Tag } from '@lucide/svelte';
	import { invalidate } from '$app/navigation';
	import Mark from '#lib/components/Mark.svelte';
	import ServerStatus from '#lib/components/ServerStatus.svelte';
	import ThemeSwitch from '#lib/components/ThemeSwitch.svelte';
	import AccountMenu from '#lib/components/AccountMenu.svelte';
	import { auth } from '#lib/api.ts';

	let { data } = $props();
	const entry = $derived(data.entry.kind === 'in' ? data.entry : null);

	// Heartbeat: a session that ended elsewhere, or a server that went away,
	// sends this page back through the layout (to sign-in or the offline screen).
	onMount(() => {
		const t = setInterval(async () => {
			try {
				if (!(await auth.session()).user) invalidate('yavka:session');
			} catch {
				invalidate('yavka:session');
			}
		}, 30_000);
		return () => clearInterval(t);
	});
</script>

<svelte:head><title>Yavka</title></svelte:head>

{#if entry}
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
				<ServerStatus state="online" version={entry.version} />
				<ThemeSwitch />
				<AccountMenu me={entry.me} />
			</div>
		</header>

		<main>
			<section class="state" aria-labelledby="empty-h">
				<div class="ico"><Radar size={26} strokeWidth={1.75} /></div>
				<p class="eyebrow">Signed in as {entry.me.username}</p>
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
				</ol>
				<p class="soon">Config support and Docker discovery arrive in the next builds.</p>
			</section>
		</main>

		<footer>
			<span>Yavka {entry.version}</span>
			<span class="r"><Lock size={15} strokeWidth={1.75} />API keys stay on the server</span>
		</footer>
	</div>
{/if}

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
		border: 1px solid var(--line);
		border-radius: var(--r-md);
		color: var(--text);
		font: var(--t-base) var(--sans);
		padding: 0 48px 0 40px;
		outline: none;
		cursor: not-allowed;
	}
	.search input::placeholder {
		color: var(--faint);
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
		gap: var(--s3);
	}

	/* ---------- empty state ---------- */
	main {
		flex: 1;
		display: grid;
		place-items: center;
		padding: var(--s7) 0;
	}
	.state {
		width: 100%;
		max-width: 620px;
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
			gap: var(--s2);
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
