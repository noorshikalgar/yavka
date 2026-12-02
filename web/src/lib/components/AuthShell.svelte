<script lang="ts">
	// The quiet frame around the setup and sign-in forms.
	import type { Snippet } from 'svelte';
	import Mark from './Mark.svelte';
	import ThemeSwitch from './ThemeSwitch.svelte';

	let { title, lede, version, children }: { title: string; lede: string; version?: string; children: Snippet } =
		$props();
</script>

<div class="shell">
	<div class="top"><ThemeSwitch /></div>
	<main class="card" aria-labelledby="auth-title">
		<div class="brand"><Mark size={32} /><b>YAVKA</b></div>
		<h1 id="auth-title">{title}</h1>
		<p class="lede">{lede}</p>
		{@render children()}
	</main>
	<p class="foot">Yavka {version ?? ''}</p>
</div>

<style>
	.shell {
		min-height: 100vh;
		display: flex;
		flex-direction: column;
		align-items: center;
		justify-content: center;
		padding: var(--s6) var(--s4);
		position: relative;
	}
	.top {
		position: absolute;
		top: var(--s4);
		right: var(--s4);
	}
	.card {
		width: 100%;
		max-width: 420px;
		padding: var(--s6);
		background: var(--tile);
		border: 1px solid var(--line);
		border-radius: var(--r-lg);
	}
	.brand {
		display: flex;
		align-items: center;
		gap: var(--s3);
		margin-bottom: var(--s5);
	}
	.brand b {
		font-weight: 700;
		letter-spacing: 0.2em;
	}
	.card:hover .brand :global(.mark) {
		transform: rotate(-20deg);
	}
	h1 {
		margin: 0 0 6px;
		font-size: var(--t-2xl);
		line-height: 1.2;
		font-weight: 600;
	}
	.lede {
		margin: 0 0 var(--s5);
		color: var(--text-2);
	}
	.foot {
		margin: var(--s4) 0 0;
		font-size: var(--t-sm);
		color: var(--faint);
	}
	@media (max-width: 480px) {
		.card {
			padding: var(--s5) var(--s4);
		}
		.shell {
			justify-content: flex-start;
			padding-top: 72px;
		}
	}
</style>
