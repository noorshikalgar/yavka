<script lang="ts">
	import { onMount, untrack } from 'svelte';
	import { CalendarDays, Check, Copy, FileCode, Keyboard, Layers, Lock, Radar, RotateCw, Search, SearchX, X } from '@lucide/svelte';
	import { invalidate } from '$app/navigation';
	import Mark from '#lib/components/Mark.svelte';
	import ServerStatus from '#lib/components/ServerStatus.svelte';
	import ThemeSwitch from '#lib/components/ThemeSwitch.svelte';
	import AccountMenu from '#lib/components/AccountMenu.svelte';
	import ServiceTile from '#lib/components/ServiceTile.svelte';
	import Bookmarks from '#lib/components/Bookmarks.svelte';
	import ConfigProblems from '#lib/components/ConfigProblems.svelte';
	import Alert from '#lib/components/Alert.svelte';
	import { auth } from '#lib/api.ts';
	import { iconFor } from '#lib/icons.ts';
	import { filterGroups, plural, serviceCount } from '#lib/dashboard.ts';

	let { data } = $props();
	const entry = $derived(data.entry.kind === 'in' ? data.entry : null);
	const dash = $derived(data.dashboard);

	let query = $state('');
	let searchEl = $state<HTMLInputElement>();
	let copied = $state(false);
	let today = $state('');

	const total = $derived(dash ? serviceCount(dash.groups) : 0);
	const shown = $derived(dash ? filterGroups(dash.groups, query) : []);
	const shownCount = $derived(serviceCount(shown));
	const empty = $derived(!!dash && total === 0 && dash.bookmarks.length === 0);
	const canCopy = typeof navigator !== 'undefined' && !!navigator.clipboard && window.isSecureContext;

	const EXAMPLE = `groups:
  - name: Infrastructure
    services:
      - name: Proxmox VE
        url: https://pve.lan:8006

bookmarks:
  - name: Router
    url: http://192.168.1.1`;

	// A session that ended elsewhere sends this page back to sign-in.
	$effect(() => {
		if (data.signedOut) untrack(() => invalidate('yavka:session'));
	});

	onMount(() => {
		today = new Date().toLocaleDateString([], { weekday: 'long', day: 'numeric', month: 'long' });
		// The config can change on disk at any time: refresh every 10 s, and
		// check the session (and the server) every 30 s.
		const refresh = setInterval(() => invalidate('yavka:dashboard'), 10_000);
		const heartbeat = setInterval(async () => {
			try {
				if (!(await auth.session()).user) invalidate('yavka:session');
			} catch {
				invalidate('yavka:session');
			}
		}, 30_000);
		const onFocus = () => invalidate('yavka:dashboard');
		window.addEventListener('focus', onFocus);
		return () => {
			clearInterval(refresh);
			clearInterval(heartbeat);
			window.removeEventListener('focus', onFocus);
		};
	});

	function typing(el: EventTarget | null) {
		const t = el as HTMLElement | null;
		return !!t && (t.tagName === 'INPUT' || t.tagName === 'TEXTAREA' || t.isContentEditable);
	}

	function onKey(e: KeyboardEvent) {
		if (e.ctrlKey || e.metaKey || e.altKey || document.querySelector('dialog[open]')) return;
		if (e.key === '/' && !typing(e.target)) {
			e.preventDefault();
			searchEl?.focus();
			searchEl?.select();
		} else if (e.key === 'Escape' && e.target === searchEl) {
			query = '';
			searchEl?.blur();
		} else if (/^[1-9]$/.test(e.key) && !typing(e.target)) {
			const links = document.querySelectorAll<HTMLAnchorElement>('a[data-tile]');
			links[Number(e.key) - 1]?.focus();
		} else if (e.key === 'Enter' && e.target === searchEl && shownCount > 0) {
			// Enter in search jumps to the first match.
			document.querySelector<HTMLAnchorElement>('a[data-tile]')?.focus();
		}
	}

	async function copyExample() {
		try {
			await navigator.clipboard.writeText(EXAMPLE);
			copied = true;
			setTimeout(() => (copied = false), 1600);
		} catch {
			/* the example is on screen */
		}
	}
</script>

<svelte:window onkeydown={onKey} />
<svelte:head><title>{dash?.title ?? 'Yavka'}</title></svelte:head>

{#if entry}
	<div class="wrap">
		<header>
			<a class="brand" href="/" aria-label="Yavka home">
				<Mark />
				<b>YAVKA</b>
			</a>

			<label class="search" class:off={total === 0}>
				<Search size={18} strokeWidth={1.75} />
				<input
					bind:this={searchEl}
					bind:value={query}
					type="search"
					placeholder={total ? `Search ${plural(total, 'service')}` : 'Add services first, then search them'}
					disabled={total === 0}
					aria-label="Search services"
					aria-controls="lab"
					autocomplete="off"
					spellcheck="false"
				/>
				{#if query}
					<button class="clear" type="button" onclick={() => ((query = ''), searchEl?.focus())} aria-label="Clear search">
						<X size={16} strokeWidth={2} />
					</button>
				{:else}
					<kbd aria-hidden="true">/</kbd>
				{/if}
			</label>

			<div class="hright">
				<ServerStatus state="online" version={entry.version} />
				<ThemeSwitch />
				<AccountMenu me={entry.me} />
			</div>
		</header>

		<main id="lab">
			{#if dash}
				<section class="hero" aria-labelledby="title">
					<p class="eyebrow"><CalendarDays size={15} strokeWidth={1.75} />{today}</p>
					<h1 id="title">{dash.title}</h1>
					<p class="lede">
						{[
							`${plural(total, 'service')} in ${plural(dash.groups.length, 'group')}`,
							dash.bookmarks.length ? plural(dash.bookmarks.length, 'bookmark') : ''
						]
							.filter(Boolean)
							.join(' · ')}
					</p>
					<ConfigProblems config={dash.config} />
				</section>

				{#if empty}
					<section class="empty" aria-labelledby="empty-h">
						<div class="ico"><Radar size={26} strokeWidth={1.75} /></div>
						<h2 id="empty-h">No services yet</h2>
						<p class="lede">
							Add them to <code>{dash.config.file ?? 'config.yml'}</code>. Yavka picks up the change a moment after you save.
						</p>
						<div class="snippet">
							<div class="snip-h">
								<FileCode size={15} strokeWidth={1.75} /><span>For example</span>
								{#if canCopy}
									<button type="button" onclick={copyExample} aria-label="Copy the example" title="Copy the example">
										{#if copied}<Check size={15} strokeWidth={2} />{:else}<Copy size={15} strokeWidth={1.75} />{/if}
									</button>
								{/if}
							</div>
							<pre>{EXAMPLE}</pre>
						</div>
					</section>
				{:else}
					<div class="body" class:with-aside={dash.bookmarks.length > 0}>
						<div class="groups">
							{#if query && shownCount === 0}
								<div class="nomatch" role="status">
									<SearchX size={22} strokeWidth={1.75} />
									<p>No service matches <b>“{query}”</b>.</p>
									<button class="btn" type="button" onclick={() => ((query = ''), searchEl?.focus())}>Clear search</button>
								</div>
							{:else}
								{#if query}
									<p class="count" role="status">{shownCount} of {plural(total, 'service')} match</p>
								{/if}
								{#each shown as g (g.id)}
									{@const GIcon = iconFor(g.icon) ?? Layers}
									<section class="group" aria-labelledby="g-{g.id}">
										<div class="group-h">
											<GIcon size={17} strokeWidth={1.75} />
											<h2 id="g-{g.id}">{g.name}</h2>
											<span class="cnt">{g.services.length}</span>
										</div>
										{#if g.services.length}
											<div class="tiles">
												{#each g.services as s, i (s.id)}
													<ServiceTile service={s} delay={Math.min(i, 12) * 25} />
												{/each}
											</div>
										{:else}
											<p class="hint">No services in this group yet.</p>
										{/if}
									</section>
								{/each}
							{/if}
						</div>
						{#if dash.bookmarks.length}
							<aside><Bookmarks links={dash.bookmarks} /></aside>
						{/if}
					</div>
				{/if}
			{:else}
				<section class="empty">
					<Alert>{data.loadError ?? 'Could not load the dashboard.'}</Alert>
					<button class="btn retry" type="button" onclick={() => invalidate('yavka:dashboard')}>
						<RotateCw size={16} strokeWidth={2} />Try again
					</button>
				</section>
			{/if}
		</main>

		<footer>
			<span><Keyboard size={15} strokeWidth={1.75} /><kbd>/</kbd> search</span>
			<span><kbd>1</kbd>–<kbd>9</kbd> jump to a service</span>
			<span class="r"><Lock size={15} strokeWidth={1.75} />Yavka {entry.version} · API keys stay on the server</span>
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
		color: var(--muted);
	}
	.search > :global(.lucide) {
		position: absolute;
		left: 13px;
		top: 50%;
		translate: 0 -50%;
		pointer-events: none;
	}
	.search:focus-within > :global(.lucide) {
		transform: rotate(-12deg) scale(1.1);
		color: var(--accent);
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
		transition:
			border-color var(--fast),
			background var(--fast);
	}
	.search input::-webkit-search-cancel-button {
		display: none;
	}
	.search input::placeholder {
		color: var(--faint);
	}
	.search input:hover {
		border-color: var(--graph);
	}
	.search input:focus {
		border-color: var(--accent);
		background: var(--hover);
	}
	.search.off {
		color: var(--faint);
	}
	.search.off input {
		cursor: not-allowed;
		border-color: var(--line);
	}
	.search kbd,
	.search .clear {
		position: absolute;
		right: 8px;
		top: 50%;
		translate: 0 -50%;
	}
	.search.off kbd {
		opacity: 0.6;
	}
	.clear {
		width: 28px;
		height: 28px;
		display: grid;
		place-items: center;
		border: 0;
		border-radius: var(--r-sm);
		background: none;
		color: var(--muted);
		cursor: pointer;
	}
	.clear:hover {
		color: var(--text);
		background: var(--raise);
	}
	.clear:hover :global(.lucide) {
		transform: rotate(90deg);
	}
	.hright {
		display: flex;
		align-items: center;
		gap: var(--s3);
	}

	/* ---------- hero ---------- */
	main {
		flex: 1;
		padding-bottom: var(--s6);
	}
	.hero {
		padding: var(--s6) 0 var(--s5);
	}
	.eyebrow {
		display: flex;
		align-items: center;
		gap: var(--s2);
		margin: 0;
		font-size: var(--t-md);
		color: var(--muted);
		min-height: 1.5em;
	}
	.eyebrow :global(.lucide) {
		color: var(--faint);
	}
	h1 {
		margin: var(--s2) 0 var(--s1);
		font-size: var(--t-3xl);
		line-height: 1.15;
		font-weight: 600;
		letter-spacing: -0.01em;
		overflow-wrap: anywhere;
	}
	.lede {
		margin: 0;
		font-size: var(--t-xl);
		color: var(--text-2);
	}

	/* ---------- groups ---------- */
	.body {
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		gap: var(--s6);
		align-items: start;
	}
	.body.with-aside {
		grid-template-columns: minmax(0, 1fr) 300px;
	}
	aside {
		position: sticky;
		top: var(--s4);
	}
	.group {
		margin-bottom: var(--s6);
	}
	.group-h {
		display: flex;
		align-items: center;
		gap: 10px;
		margin-bottom: 14px;
		color: var(--accent);
	}
	.group-h h2 {
		margin: 0;
		font-size: var(--t-sm);
		font-weight: 700;
		letter-spacing: 0.1em;
		text-transform: uppercase;
		color: var(--text-2);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.group-h .cnt {
		font: 500 var(--t-sm) var(--mono);
		color: var(--muted);
		background: var(--raise);
		border: 1px solid var(--line);
		border-radius: 999px;
		padding: 0 8px;
	}
	.group-h::after {
		content: '';
		flex: 1;
		height: 1px;
		background: var(--line);
	}
	.tiles {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(260px, 1fr));
		gap: var(--s3);
	}
	.count {
		margin: 0 0 var(--s4);
		font-size: var(--t-md);
		color: var(--muted);
	}
	.nomatch {
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		gap: var(--s3);
		padding: var(--s5);
		border: 1px dashed var(--line-2);
		border-radius: var(--r-lg);
		color: var(--muted);
	}
	.nomatch p {
		margin: 0;
		color: var(--text-2);
	}
	.nomatch b {
		color: var(--text);
		font-weight: 600;
		overflow-wrap: anywhere;
	}

	/* ---------- empty ---------- */
	.empty {
		max-width: 640px;
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		gap: var(--s3);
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
	}
	.empty:hover .ico :global(.lucide) {
		transform: scale(1.08) rotate(-8deg);
	}
	.empty h2 {
		margin: 0;
		font-size: var(--t-2xl);
		font-weight: 600;
	}
	code {
		font-family: var(--mono);
		font-size: 0.92em;
		color: var(--second);
		overflow-wrap: anywhere;
	}
	.snippet {
		width: 100%;
		border: 1px solid var(--line);
		border-radius: var(--r-lg);
		background: var(--tile);
		overflow: hidden;
	}
	.snip-h {
		display: flex;
		align-items: center;
		gap: var(--s2);
		padding: var(--s2) var(--s3);
		border-bottom: 1px solid var(--line);
		font-size: var(--t-sm);
		color: var(--muted);
	}
	.snip-h button {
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
	.snip-h button:hover {
		color: var(--text);
		border-color: var(--line-2);
	}
	.snip-h button:hover :global(.lucide) {
		transform: translateY(-1px);
	}
	pre {
		margin: 0;
		padding: var(--s3) var(--s4);
		font: var(--t-md) / 1.6 var(--mono);
		color: var(--text-2);
		overflow-x: auto;
	}
	.retry:hover :global(.lucide) {
		transform: rotate(180deg);
	}
	.hint {
		margin: 0;
		font-size: var(--t-md);
		color: var(--muted);
	}

	/* ---------- footer ---------- */
	footer {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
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

	/* ---------- smaller screens ---------- */
	@media (max-width: 1080px) {
		.body.with-aside {
			grid-template-columns: minmax(0, 1fr);
		}
		aside {
			position: static;
		}
	}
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
		.hero {
			padding: var(--s5) 0 var(--s4);
		}
		h1 {
			font-size: 29px;
		}
		.lede {
			font-size: var(--t-lg);
		}
		.tiles {
			grid-template-columns: minmax(0, 1fr);
		}
		footer span:not(.r) {
			display: none;
		}
		footer .r {
			margin-left: 0;
		}
	}
</style>
