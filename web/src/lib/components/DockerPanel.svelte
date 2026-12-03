<script lang="ts">
	// Docker, for admins: is it reachable, and which containers have no tile
	// yet. The dialog gives copyable labels (for compose) or a config.yml block.
	import { Check, ChevronRight, CircleAlert, Container, Copy, FilePlus, FileCode, Tag, X } from '@lucide/svelte';
	import { iconFor } from '#lib/icons.ts';
	import { plural } from '#lib/dashboard.ts';
	import { addHref, labelsFor, stateWord, yamlFor, type DockerInfo, type Suggestion } from '#lib/docker.ts';

	let { info }: { info: DockerInfo } = $props();

	let dialog = $state<HTMLDialogElement>();
	let open = $state(false);
	let format = $state<'labels' | 'yaml'>('labels');
	let copied = $state('');

	const list = $derived(info.suggestions ?? []);
	const host = $derived(info.host || (typeof location === 'undefined' ? 'localhost' : location.hostname));
	const canCopy = typeof navigator !== 'undefined' && !!navigator.clipboard && typeof window !== 'undefined' && window.isSecureContext;
	const snippet = (s: Suggestion) => (format === 'labels' ? labelsFor(s) : yamlFor(s, host));

	$effect(() => {
		if (!dialog) return;
		if (open && !dialog.open) dialog.showModal();
		else if (!open && dialog.open) dialog.close();
	});

	async function copy(s: Suggestion) {
		try {
			await navigator.clipboard.writeText(snippet(s));
			copied = s.name;
			setTimeout(() => (copied = copied === s.name ? '' : copied), 1600);
		} catch {
			/* the text is on screen to select */
		}
	}
</script>

<section class="panel" aria-labelledby="docker-h">
	<div class="p-h">
		<Container size={17} strokeWidth={1.75} />
		<h2 id="docker-h">Docker</h2>
		{#if info.connected}
			<span class="r ok"><span class="dot"></span>{plural(info.containers ?? 0, 'container')}</span>
		{:else}
			<span class="r bad"><span class="dot"></span>Not reachable</span>
		{/if}
	</div>
	<div class="p-b">
		{#if info.error}
			<p class="err"><CircleAlert size={16} strokeWidth={1.75} /><span>{info.error}</span></p>
		{/if}
		<p class="line">
			<Tag size={15} strokeWidth={1.75} />
			<span>{plural(info.labelled ?? 0, 'container')} with <code>yavka.enable</code> labels</span>
		</p>
		{#if info.suggest !== false && list.length}
			<button class="more" type="button" onclick={() => (open = true)}>
				<span><b>{list.length}</b> without a tile</span>
				<ChevronRight size={16} strokeWidth={2} />
			</button>
		{:else if info.connected && info.suggest !== false}
			<p class="line muted">Every container with a web port has a tile.</p>
		{/if}
	</div>
</section>

<dialog bind:this={dialog} onclose={() => (open = false)} aria-labelledby="dk-title">
	<div class="head">
		<div>
			<h2 id="dk-title">Containers without a tile</h2>
			<p class="sub">
				Add the labels to the container in compose, or the block to config.yml. Yavka picks it up on its own.
			</p>
		</div>
		<button class="x" type="button" onclick={() => (open = false)} aria-label="Close"><X size={18} strokeWidth={1.75} /></button>
	</div>

	<div class="seg" role="radiogroup" aria-label="Format">
		<button type="button" role="radio" aria-checked={format === 'labels'} onclick={() => (format = 'labels')}>
			<Tag size={15} strokeWidth={1.75} />Compose labels
		</button>
		<button type="button" role="radio" aria-checked={format === 'yaml'} onclick={() => (format = 'yaml')}>
			<FileCode size={15} strokeWidth={1.75} />config.yml
		</button>
	</div>

	<ul class="list">
		{#each list as s (s.name)}
			{@const Icon = iconFor(s.icon) ?? Container}
			<li>
				<div class="item-h">
					<span class="ico"><Icon size={18} strokeWidth={1.75} /></span>
					<div class="who">
						<b>{s.name}</b>
						<span class="img" title={s.image}>{s.image}</span>
					</div>
					<span class="state" class:run={s.state === 'running'}>{stateWord(s.state)}</span>
				</div>
				<div class="meta">
					{#if s.ports.length}
						{#each s.ports as p (p.public)}<span class="port" class:main={p.public === s.port}>{p.public}{p.public !== p.private ? `→${p.private}` : ''}</span>{/each}
					{:else}
						<span class="muted">No published ports</span>
					{/if}
					<a class="add" href={addHref(s, host, info.group)}><FilePlus size={15} strokeWidth={1.75} />Add to config</a>
				</div>
				<div class="code">
					<pre>{snippet(s)}</pre>
					{#if canCopy}
						<button class="copy" type="button" onclick={() => copy(s)} aria-label="Copy for {s.name}">
							{#if copied === s.name}<Check size={15} strokeWidth={2} />Copied{:else}<Copy size={15} strokeWidth={1.75} />Copy{/if}
						</button>
					{/if}
				</div>
			</li>
		{/each}
	</ul>
	{#if format === 'labels'}
		<p class="foot">To never suggest a container, give it <code>yavka.enable: "false"</code>.</p>
	{:else}
		<p class="foot">Links use <code>{host}</code>. Set <code>docker.host</code> in config.yml to change that.</p>
	{/if}
</dialog>

<style>
	.panel {
		background: var(--tile);
		border: 1px solid var(--line);
		border-radius: var(--r-lg);
	}
	.p-h {
		display: flex;
		align-items: center;
		gap: 9px;
		padding: 13px var(--s4);
		border-bottom: 1px solid var(--line);
		color: var(--accent);
	}
	.p-h h2 {
		margin: 0;
		font-size: var(--t-sm);
		font-weight: 700;
		letter-spacing: 0.1em;
		text-transform: uppercase;
		color: var(--text-2);
	}
	.r {
		margin-left: auto;
		display: flex;
		align-items: center;
		gap: 7px;
		font-size: var(--t-sm);
		color: var(--muted);
		white-space: nowrap;
	}
	.dot {
		width: 8px;
		height: 8px;
		border-radius: 50%;
		background: var(--ok);
	}
	.r.bad .dot {
		background: var(--down);
	}
	.p-b {
		padding: 12px var(--s4) var(--s4);
		display: grid;
		gap: 10px;
	}
	.line,
	.err {
		display: flex;
		gap: var(--s2);
		align-items: flex-start;
		margin: 0;
		font-size: var(--t-md);
		line-height: 1.45;
		color: var(--text-2);
	}
	.line :global(.lucide) {
		flex: none;
		margin-top: 3px;
		color: var(--muted);
	}
	.err {
		font-size: var(--t-sm);
		color: var(--down);
		overflow-wrap: anywhere;
	}
	.err :global(.lucide) {
		flex: none;
		margin-top: 2px;
	}
	.muted {
		color: var(--faint);
		font-size: var(--t-sm);
	}
	code {
		font-family: var(--mono);
		font-size: 0.92em;
		color: var(--second);
	}
	.more {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: var(--s2);
		width: 100%;
		min-height: 40px;
		padding: 0 12px;
		background: var(--raise);
		border: 1px solid var(--line-2);
		border-radius: var(--r-md);
		color: var(--text);
		font: inherit;
		font-size: var(--t-md);
		cursor: pointer;
		transition:
			border-color var(--fast),
			background var(--fast);
	}
	.more b {
		color: var(--accent);
		font-family: var(--mono);
	}
	.more:hover {
		border-color: var(--accent);
		background: var(--hover);
	}
	.more:hover :global(.lucide) {
		transform: translateX(3px);
	}
	.more:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
	}

	dialog {
		width: min(640px, calc(100vw - 32px));
		max-height: min(86vh, 900px);
		padding: var(--s5);
		background: var(--tile);
		color: var(--text);
		border: 1px solid var(--line-2);
		border-radius: var(--r-lg);
		box-shadow: 0 24px 64px rgba(0, 0, 0, 0.6);
	}
	dialog[open] {
		display: flex;
		flex-direction: column;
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
		align-items: flex-start;
		justify-content: space-between;
		gap: var(--s3);
	}
	.head h2 {
		margin: 0;
		font-size: 20px;
		font-weight: 600;
	}
	.sub {
		margin: 6px 0 0;
		font-size: var(--t-md);
		color: var(--muted);
		line-height: 1.45;
	}
	.x {
		flex: none;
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
	.seg {
		display: inline-flex;
		align-self: flex-start;
		margin: var(--s4) 0 var(--s3);
		padding: 3px;
		gap: 3px;
		background: var(--raise);
		border: 1px solid var(--line);
		border-radius: var(--r-md);
	}
	.seg button {
		display: flex;
		align-items: center;
		gap: 6px;
		min-height: 34px;
		padding: 0 12px;
		border: 0;
		border-radius: calc(var(--r-md) - 2px);
		background: none;
		color: var(--muted);
		font: inherit;
		font-size: var(--t-md);
		cursor: pointer;
	}
	.seg button:hover {
		color: var(--text);
	}
	.seg button[aria-checked='true'] {
		background: var(--tile);
		color: var(--text);
		box-shadow: inset 0 0 0 1px var(--line-2);
	}
	.seg button[aria-checked='true'] :global(.lucide) {
		color: var(--accent);
	}
	.seg button:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: 1px;
	}
	.list {
		list-style: none;
		margin: 0;
		padding: 0 4px 0 0;
		overflow-y: auto;
		display: grid;
		gap: var(--s3);
	}
	.list li {
		padding: 12px;
		border: 1px solid var(--line);
		border-radius: var(--r-md);
		background: var(--bg);
	}
	.item-h {
		display: flex;
		align-items: center;
		gap: 10px;
	}
	.ico {
		flex: none;
		width: 34px;
		height: 34px;
		display: grid;
		place-items: center;
		border-radius: var(--r-sm);
		background: var(--raise);
		color: var(--text-2);
	}
	.who {
		min-width: 0;
		display: grid;
	}
	.who b {
		font-weight: 600;
		font-size: var(--t-base);
	}
	.img {
		font: var(--t-sm) var(--mono);
		color: var(--muted);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.state {
		margin-left: auto;
		flex: none;
		padding: 2px 8px;
		border-radius: 999px;
		border: 1px solid var(--line-2);
		font-size: var(--t-xs);
		color: var(--muted);
	}
	.state.run {
		color: var(--ok);
		border-color: color-mix(in srgb, var(--ok) 45%, transparent);
	}
	.meta {
		display: flex;
		flex-wrap: wrap;
		gap: 6px;
		margin: 10px 0 8px;
	}
	.add {
		margin-left: auto;
		display: inline-flex;
		align-items: center;
		gap: 5px;
		color: var(--accent);
		font-size: var(--t-sm);
		text-decoration: underline;
		text-underline-offset: 3px;
		border-radius: var(--r-sm);
	}
	.add:hover :global(.lucide) {
		transform: translateY(-1px);
	}
	.port {
		padding: 1px 7px;
		border-radius: var(--r-sm);
		background: var(--raise);
		font: var(--t-sm) var(--mono);
		color: var(--text-2);
	}
	.port.main {
		color: var(--accent);
		box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--accent) 45%, transparent);
	}
	.code {
		position: relative;
	}
	pre {
		margin: 0;
		padding: 10px 12px;
		padding-right: 88px;
		background: var(--raise);
		border: 1px solid var(--line);
		border-radius: var(--r-sm);
		font: var(--t-sm) / 1.5 var(--mono);
		color: var(--text);
		overflow-x: auto;
		user-select: all;
	}
	.copy {
		position: absolute;
		top: 6px;
		right: 6px;
		display: flex;
		align-items: center;
		gap: 5px;
		min-height: 30px;
		padding: 0 10px;
		background: var(--tile);
		border: 1px solid var(--line-2);
		border-radius: var(--r-sm);
		color: var(--text-2);
		font: inherit;
		font-size: var(--t-sm);
		cursor: pointer;
	}
	.copy:hover {
		color: var(--text);
		border-color: var(--accent);
	}
	.copy:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: 1px;
	}
	.foot {
		margin: var(--s3) 0 0;
		font-size: var(--t-sm);
		color: var(--muted);
	}
	@media (max-width: 560px) {
		dialog {
			padding: var(--s4);
		}
		pre {
			padding-right: 12px;
			padding-top: 42px;
		}
	}
</style>
