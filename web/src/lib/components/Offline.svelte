<script lang="ts">
	// Shown when the server cannot be reached. Retries on its own with backoff
	// and calls `onback` once the server answers again.
	import { onMount } from 'svelte';
	import { RotateCw, ServerOff } from '@lucide/svelte';
	import { ApiError, getHealth } from '#lib/api.ts';

	let { error, onback }: { error: ApiError; onback: () => void } = $props();

	let retrying = $state(false);
	let retryIn = $state(2);
	let detail = $state('');
	let failures = 0;
	let timer: ReturnType<typeof setTimeout> | undefined;

	function explain(e: ApiError): string {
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

	function schedule(seconds: number) {
		retryIn = seconds;
		const tick = () => {
			retryIn--;
			if (retryIn <= 0) attempt();
			else timer = setTimeout(tick, 1000);
		};
		clearTimeout(timer);
		timer = setTimeout(tick, 1000);
	}

	async function attempt() {
		clearTimeout(timer);
		retrying = true;
		try {
			await getHealth();
			onback();
		} catch (e) {
			detail = explain(e instanceof ApiError ? e : new ApiError('offline', 'Cannot reach the Yavka server.'));
			failures++;
			schedule(Math.min(30, 2 ** failures));
		} finally {
			retrying = false;
		}
	}

	onMount(() => {
		detail = explain(error);
		schedule(2);
		return () => clearTimeout(timer);
	});
</script>

<svelte:head><title>Offline · Yavka</title></svelte:head>

<main class="off" aria-labelledby="off-h">
	<div class="ico"><ServerOff size={26} strokeWidth={1.75} /></div>
	<h1 id="off-h">Can't reach the Yavka server</h1>
	<p class="lede">{detail}</p>
	<div class="row">
		<button class="btn retry" type="button" onclick={attempt} disabled={retrying}>
			<span class:spin={retrying}><RotateCw size={16} strokeWidth={2} /></span>
			{retrying ? 'Trying…' : 'Try again'}
		</button>
		<span class="hint">{retrying ? 'Checking now' : `Next try in ${retryIn} s`}</span>
	</div>
</main>

<style>
	.off {
		min-height: 100vh;
		max-width: 620px;
		margin: 0 auto;
		padding: var(--s4);
		display: flex;
		flex-direction: column;
		justify-content: center;
	}
	.ico {
		width: 52px;
		height: 52px;
		display: grid;
		place-items: center;
		border-radius: var(--r-lg);
		border: 1px solid var(--down-line);
		background: var(--down-bg);
		color: var(--down);
		margin-bottom: var(--s4);
	}
	h1 {
		margin: 0 0 var(--s2);
		font-size: var(--t-3xl);
		line-height: 1.15;
		font-weight: 600;
	}
	.lede {
		margin: 0;
		font-size: var(--t-xl);
		color: var(--text-2);
	}
	.row {
		display: flex;
		align-items: center;
		gap: var(--s4);
		margin-top: var(--s5);
		flex-wrap: wrap;
	}
	.retry span {
		display: inline-flex;
	}
	.retry:hover :global(.lucide) {
		transform: rotate(180deg);
	}
	@media (max-width: 760px) {
		h1 {
			font-size: 29px;
		}
	}
</style>
