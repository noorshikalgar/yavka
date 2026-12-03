<script lang="ts">
	// The config editor, for admins: edit config.yml and the files it
	// includes, see problems as you type, review the change, then save.
	// Every save keeps a backup of what was there.
	import { onMount, tick } from 'svelte';
	import {
		ArrowLeft,
		CircleCheck,
		CircleX,
		FileText,
		History,
		LoaderCircle,
		Lock,
		Plus,
		Save,
		TriangleAlert,
		Undo2
	} from '@lucide/svelte';
	import { beforeNavigate, replaceState } from '$app/navigation';
	import { page } from '$app/state';
	import AccountMenu from '#lib/components/AccountMenu.svelte';
	import AddServiceDialog from '#lib/components/AddServiceDialog.svelte';
	import DiffView from '#lib/components/DiffView.svelte';
	import Mark from '#lib/components/Mark.svelte';
	import ThemeSwitch from '#lib/components/ThemeSwitch.svelte';
	import { ApiError } from '#lib/api.ts';
	import {
		addService,
		configApi,
		diffCounts,
		lineDiff,
		lineRange,
		type BackupInfo,
		type ConfigFile,
		type NewService,
		type Verdict
	} from '#lib/config.ts';
	import { plural, where, type Problem } from '#lib/dashboard.ts';
	import { ago } from '#lib/health.ts';

	let { data } = $props();
	const me = $derived(data.entry.kind === 'in' ? data.entry.me : null);

	let files = $state<ConfigFile[]>([]);
	let current = $state('');
	let text = $state('');
	let saved = $state('');
	let hash = $state('');
	let opening = $state(false);
	let verdict = $state<Verdict | null>(null);
	let checking = $state(false);
	let checkError = $state('');
	let backups = $state<BackupInfo[]>([]);
	let reviewOpen = $state(false);
	let saving = $state(false);
	let saveError = $state('');
	let conflict = $state('');
	let notice = $state('');
	let fail = $state('');
	let addOpen = $state(false);
	let addInitial = $state<Partial<NewService>>({});
	let cursor = $state({ line: 1, col: 1 });
	let now = $state(Date.now() / 1000);

	let ta = $state<HTMLTextAreaElement>();
	let gutter = $state<HTMLDivElement>();
	let review = $state<HTMLDialogElement>();
	let escaped = false;

	const dirty = $derived(text !== saved);
	const file = $derived(files.find((f) => f.path === current));
	const writable = $derived(file?.writable ?? true);
	const lineCount = $derived(text.split('\n').length);
	const mine = (p: Problem) => p.file === current || (p.file == null && current === data.overview?.main);
	const errorLines = $derived(new Set((verdict?.errors ?? []).filter(mine).map((p) => p.line ?? 0)));
	const warnLines = $derived(new Set((verdict?.warnings ?? []).filter(mine).map((p) => p.line ?? 0)));
	const diff = $derived(reviewOpen ? lineDiff(saved, text) : []);
	const counts = $derived(diffCounts(diff));

	const message = (e: unknown, fallback: string) => (e instanceof ApiError ? e.message : fallback);

	onMount(() => {
		files = data.overview?.files ?? [];
		const start = data.want && files.some((f) => f.path === data.want) ? data.want : (data.overview?.main ?? '');
		if (start) void open(start, true);
		const tickTimer = setInterval(() => (now = Date.now() / 1000), 30_000);
		return () => clearInterval(tickTimer);
	});

	async function open(path: string, first = false) {
		if (!first && path === current) return;
		if (dirty && !confirm(`Your changes to ${current} are not saved. Leave them?`)) return;
		opening = true;
		fail = '';
		notice = '';
		conflict = '';
		saveError = '';
		try {
			const f = await configApi.read(path);
			current = f.path;
			text = saved = f.text;
			hash = f.hash;
			verdict = null;
			void loadBackups();
			if (first) prefill();
		} catch (e) {
			fail = message(e, 'Could not open the file.');
		} finally {
			opening = false;
		}
	}

	/** `/config?add=1&name=…&url=…` (from the Docker panel) opens "Add a service" filled in. */
	function prefill() {
		const p = page.url.searchParams;
		const line = Number(p.get('line'));
		if (line > 0) {
			void tick().then(() => jumpTo(line));
			replaceState('/config', {});
		}
		if (!p.has('add')) return;
		const pick = (k: string) => p.get(k) ?? undefined;
		addInitial = {
			name: pick('name'),
			url: pick('url'),
			group: pick('group'),
			icon: pick('icon'),
			container: pick('container')
		};
		addOpen = true;
		replaceState('/config', {});
	}

	async function loadBackups() {
		try {
			backups = (await configApi.backups(current)).backups;
		} catch {
			backups = [];
		}
	}

	// Check the text a moment after typing stops.
	let seq = 0;
	$effect(() => {
		const [path, body] = [current, text];
		if (!path) return;
		const timer = setTimeout(async () => {
			const mineSeq = ++seq;
			checking = true;
			try {
				const v = await configApi.check(path, body);
				if (mineSeq === seq) {
					verdict = v;
					checkError = '';
				}
			} catch (e) {
				if (mineSeq === seq) checkError = message(e, 'Could not check the file.');
			} finally {
				if (mineSeq === seq) checking = false;
			}
		}, 450);
		return () => clearTimeout(timer);
	});

	function openReview() {
		if (!dirty) {
			notice = 'Nothing to save: the file is as it was.';
			return;
		}
		saveError = '';
		reviewOpen = true;
	}

	$effect(() => {
		if (!review) return;
		if (reviewOpen && !review.open) review.showModal();
		else if (!reviewOpen && review.open) review.close();
	});

	async function save() {
		saving = true;
		saveError = '';
		try {
			const r = await configApi.save(current, text, hash);
			hash = r.hash;
			saved = text;
			reviewOpen = false;
			conflict = '';
			notice = r.unchanged ? 'Nothing changed.' : `Saved ${current}. The dashboard has the change now.`;
			void loadBackups();
			configApi
				.overview()
				.then((o) => (files = o.files))
				.catch(() => {});
		} catch (e) {
			if (e instanceof ApiError && e.status === 409) {
				conflict = e.message;
				reviewOpen = false;
			} else if (e instanceof ApiError && e.status === 422) {
				const body = (e.body ?? {}) as { errors?: Problem[] };
				verdict = { errors: body.errors ?? [], warnings: verdict?.warnings ?? [], summary: null };
				saveError = e.message;
			} else {
				saveError = message(e, 'Could not save the file.');
			}
		} finally {
			saving = false;
		}
	}

	function discard() {
		if (!dirty || !confirm(`Undo all your changes to ${current} since it was opened or saved?`)) return;
		text = saved;
		notice = 'Changes undone.';
	}

	async function reopen() {
		saved = '\u0000'; // let open() replace the text without asking again
		text = saved;
		await open(current, true);
	}

	async function loadBackup(b: BackupInfo) {
		if (dirty && !confirm(`Your changes to ${current} are not saved. Replace them with the backup?`)) return;
		try {
			const full = await configApi.backup(b.id);
			text = full.text;
			notice = `Loaded the version from ${ago(b.at, now)}. Review and save to bring it back.`;
			await tick();
			ta?.focus();
		} catch (e) {
			fail = message(e, 'Could not open the backup.');
		}
	}

	function onAdd(s: NewService): string | null {
		const r = addService(text, s);
		if ('error' in r) return r.error;
		text = r.text;
		notice = `Added ${s.name.trim()} to ${s.group.trim()}. Review and save to keep it.`;
		void tick().then(() => jumpTo(r.line));
		return null;
	}

	async function jumpTo(line: number | null) {
		if (!ta || !line) return;
		const [a, b] = lineRange(text, line);
		ta.focus();
		ta.setSelectionRange(a, b);
		const lh = parseFloat(getComputedStyle(ta).lineHeight) || 20;
		ta.scrollTop = Math.max(0, (line - 1) * lh - ta.clientHeight / 3);
		syncScroll();
		updateCursor();
	}

	function syncScroll() {
		if (gutter && ta) gutter.scrollTop = ta.scrollTop;
	}

	function updateCursor() {
		if (!ta) return;
		const before = text.slice(0, ta.selectionStart);
		const nl = before.lastIndexOf('\n');
		cursor = { line: before.split('\n').length, col: ta.selectionStart - nl };
	}

	/** Puts text in place of the selection, keeping the browser's undo. */
	function insert(s: string) {
		if (!ta) return;
		if (!document.execCommand?.('insertText', false, s)) {
			ta.setRangeText(s, ta.selectionStart, ta.selectionEnd, 'end');
			text = ta.value;
		}
	}

	function onEditorKey(e: KeyboardEvent) {
		if (e.key === 'Escape') {
			escaped = true;
			return;
		}
		// Tab indents; Esc then Tab leaves the editor, so the keyboard never gets stuck.
		if (e.key === 'Tab' && !escaped && !e.ctrlKey && !e.altKey && !e.metaKey && ta) {
			e.preventDefault();
			if (e.shiftKey) {
				const start = text.lastIndexOf('\n', ta.selectionStart - 1) + 1;
				const spaces = text.slice(start).match(/^ {1,2}/)?.[0].length ?? 0;
				if (spaces) {
					ta.setSelectionRange(start, start + spaces);
					insert('');
				}
			} else insert('  ');
		}
		escaped = false;
	}

	function onWindowKey(e: KeyboardEvent) {
		if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 's') {
			e.preventDefault();
			if (current && writable && !reviewOpen) openReview();
		}
	}

	beforeNavigate(({ cancel, willUnload }) => {
		if (dirty && !willUnload && !confirm(`Your changes to ${current} are not saved. Leave them?`)) cancel();
	});

	function onBeforeUnload(e: BeforeUnloadEvent) {
		if (dirty) e.preventDefault();
	}
</script>

<svelte:head><title>Config · Yavka</title></svelte:head>
<svelte:window onkeydown={onWindowKey} onbeforeunload={onBeforeUnload} />

<div class="wrap">
	<header>
		<a class="brand" href="/" aria-label="Yavka home">
			<Mark />
			<b>YAVKA</b>
		</a>
		<a class="back" href="/"><ArrowLeft size={17} strokeWidth={1.75} />Dashboard</a>
		<div class="hright">
			<ThemeSwitch />
			{#if me}<AccountMenu {me} />{/if}
		</div>
	</header>

	{#if data.loadError || !data.overview}
		<div class="empty">
			<Lock size={28} strokeWidth={1.5} />
			<h1>Config</h1>
			<p>{data.loadError ?? 'Could not load the config.'}</p>
			<a class="btn" href="/"><ArrowLeft size={17} strokeWidth={1.75} />Back to the dashboard</a>
		</div>
	{:else}
		<div class="title">
			<h1>Config</h1>
			<p>Files in <code>{data.overview.dir}</code>. Saving checks the change first and keeps a backup of what was there.</p>
		</div>

		{#if files.length > 1}
			<nav class="files" aria-label="Config files">
				{#each files as f (f.path)}
					<button type="button" class:on={f.path === current} aria-current={f.path === current ? 'true' : undefined} onclick={() => open(f.path)}>
						<FileText size={15} strokeWidth={1.75} />
						<span>{f.path}</span>
						{#if f.path === current && dirty}<span class="dot" title="Not saved"></span>{/if}
						{#if !f.writable}<Lock size={13} strokeWidth={2} />{/if}
					</button>
				{/each}
			</nav>
		{/if}

		<div class="work">
			<section class="editor" aria-labelledby="ed-h">
				<div class="bar">
					<h2 id="ed-h">
						<FileText size={17} strokeWidth={1.75} />
						<span class="path">{current || '…'}</span>
						{#if opening}<LoaderCircle class="spin" size={15} strokeWidth={2} />{/if}
						{#if dirty}<span class="chip warn">Not saved</span>{:else if current}<span class="chip">Saved</span>{/if}
					</h2>
					<div class="tools">
						<button class="btn sm" type="button" onclick={() => ((addInitial = {}), (addOpen = true))} disabled={!current || !writable}>
							<Plus size={16} strokeWidth={2} /><span class="long">Add a service</span><span class="short">Add</span>
						</button>
						<button class="btn sm" type="button" onclick={discard} disabled={!dirty}>
							<Undo2 size={16} strokeWidth={1.75} /><span class="long">Undo changes</span><span class="short">Undo</span>
						</button>
						<button class="btn sm btn-primary" type="button" onclick={openReview} disabled={!current || !writable || !dirty}>
							<Save size={16} strokeWidth={1.75} /><span class="long">Review and save</span><span class="short">Save</span>
						</button>
					</div>
				</div>

				{#if !writable}
					<p class="note warn"><Lock size={16} strokeWidth={1.75} />Yavka may not write this file. Change it on the server, or mount the config folder without <code>:ro</code>.</p>
				{/if}
				{#if conflict}
					<div class="note bad" role="alert">
						<CircleX size={16} strokeWidth={1.75} />
						<span>{conflict}</span>
						<button class="link" type="button" onclick={reopen}>Open the saved file</button>
					</div>
				{/if}
				{#if fail}<p class="note bad" role="alert"><CircleX size={16} strokeWidth={1.75} />{fail}</p>{/if}
				{#if notice}<p class="note ok" role="status"><CircleCheck size={16} strokeWidth={1.75} />{notice}</p>{/if}

				<div class="code">
					<div class="gutter" bind:this={gutter} aria-hidden="true">
						{#each { length: lineCount } as _, i (i)}
							<span class:err={errorLines.has(i + 1)} class:wrn={!errorLines.has(i + 1) && warnLines.has(i + 1)}>{i + 1}</span>
						{/each}
					</div>
					<textarea
						bind:this={ta}
						bind:value={text}
						onscroll={syncScroll}
						onkeydown={onEditorKey}
						onkeyup={updateCursor}
						onclick={updateCursor}
						onselect={updateCursor}
						readonly={!writable || opening}
						wrap="off"
						spellcheck="false"
						autocomplete="off"
						autocapitalize="off"
						aria-label="Contents of {current}"
						aria-describedby="ed-foot"
					></textarea>
				</div>
				<p class="foot" id="ed-foot">
					<span>Line {cursor.line}, column {cursor.col}</span>
					<span>{plural(lineCount, 'line')}</span>
					<span class="keys"><kbd>Ctrl</kbd> <kbd>S</kbd> review and save</span>
					<span class="keys"><kbd>Esc</kbd> then <kbd>Tab</kbd> leaves the editor</span>
				</p>
			</section>

			<aside>
				<section class="panel" aria-labelledby="chk-h" aria-live="polite">
					<div class="p-h">
						{#if checking && !verdict}
							<LoaderCircle class="spin" size={17} strokeWidth={2} />
							<h2 id="chk-h">Checking…</h2>
						{:else if verdict?.errors.length}
							<CircleX class="bad" size={17} strokeWidth={1.75} />
							<h2 id="chk-h">{plural(verdict.errors.length, 'problem')}</h2>
						{:else if verdict}
							<CircleCheck class="good" size={17} strokeWidth={1.75} />
							<h2 id="chk-h">No problems</h2>
						{:else}
							<CircleCheck size={17} strokeWidth={1.75} />
							<h2 id="chk-h">Check</h2>
						{/if}
						{#if checking && verdict}<LoaderCircle class="spin r" size={15} strokeWidth={2} />{/if}
					</div>
					<div class="p-b">
						{#if checkError}<p class="small bad">{checkError}</p>{/if}
						{#if verdict?.summary}
							<p class="small">
								With this text: {plural(verdict.summary.services, 'service')} in {plural(verdict.summary.groups, 'group')},
								{plural(verdict.summary.bookmarks, 'bookmark')}.
							</p>
						{:else if verdict?.errors.length}
							<p class="small">The dashboard keeps the last version that worked until these are fixed.</p>
						{/if}
						{#if verdict && (verdict.errors.length || verdict.warnings.length)}
							<ul class="problems">
								{#each [...verdict.errors, ...verdict.warnings] as p, i (i)}
									<li class={p.severity}>
										{#if p.severity === 'error'}<CircleX size={15} strokeWidth={2} />{:else}<TriangleAlert size={15} strokeWidth={2} />{/if}
										<div>
											{#if mine(p) && p.line}
												<button class="where" type="button" onclick={() => jumpTo(p.line)}>Line {p.line}</button>
											{:else}
												<code class="where">{where(p)}</code>
											{/if}
											<span>{p.message}</span>
										</div>
									</li>
								{/each}
							</ul>
						{/if}
					</div>
				</section>

				<section class="panel" aria-labelledby="bk-h">
					<div class="p-h">
						<History size={17} strokeWidth={1.75} />
						<h2 id="bk-h">Backups</h2>
						<span class="r">{backups.length || ''}</span>
					</div>
					<div class="p-b">
						{#if backups.length}
							<ul class="backups">
								{#each backups as b (b.id)}
									<li>
										<div>
											<b title={new Date(b.at * 1000).toLocaleString()}>{ago(b.at, now)}</b>
											<span>{b.actor ?? 'someone'} saved over it · {(b.size / 1024).toFixed(1)} KB</span>
										</div>
										<button class="btn sm" type="button" onclick={() => loadBackup(b)} disabled={!writable}>Load</button>
									</li>
								{/each}
							</ul>
							<p class="small">Loading puts the old text in the editor. Nothing changes until you save. The last 30 are kept.</p>
						{:else}
							<p class="small">None yet. Each save here keeps the text it replaced, so you can go back.</p>
						{/if}
					</div>
				</section>
			</aside>
		</div>
	{/if}
</div>

<dialog bind:this={review} onclose={() => (reviewOpen = false)} aria-labelledby="rv-h" class="review">
	<div class="rv-head">
		<h2 id="rv-h"><Save size={20} strokeWidth={1.75} />Save {current}?</h2>
		<p>
			<span class="plus">+{counts.added}</span> <span class="minus">−{counts.removed}</span>
			<span>·</span>
			{#if counts.added && counts.removed}{plural(counts.added, 'line')} added, {counts.removed} removed.
			{:else if counts.added}{plural(counts.added, 'line')} added.
			{:else}{plural(counts.removed, 'line')} removed.{/if}
		</p>
	</div>
	{#if reviewOpen}<DiffView {diff} />{/if}
	{#if verdict?.errors.length}
		<p class="note bad"><CircleX size={16} strokeWidth={1.75} />The check found {plural(verdict.errors.length, 'problem')}. Yavka will not save a change that breaks the config.</p>
	{/if}
	{#if saveError}<p class="note bad" role="alert"><CircleX size={16} strokeWidth={1.75} />{saveError}</p>{/if}
	<div class="rv-actions">
		<button class="btn" type="button" onclick={() => (reviewOpen = false)}>Keep editing</button>
		<button class="btn btn-primary" type="button" onclick={save} disabled={saving}>
			{#if saving}<LoaderCircle class="spin" size={17} strokeWidth={2} />Saving…{:else}<Save size={17} strokeWidth={1.75} />Save{/if}
		</button>
	</div>
</dialog>

<AddServiceDialog bind:open={addOpen} groups={data.groups} initial={addInitial} onadd={onAdd} />

<style>
	.wrap {
		max-width: 1360px;
		min-height: 100vh;
		margin: 0 auto;
		padding: var(--s5) var(--s6) var(--s6);
		display: flex;
		flex-direction: column;
	}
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
	.back {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		height: 36px;
		padding: 0 10px;
		border-radius: var(--r-md);
		color: var(--text-2);
		text-decoration: none;
		font-size: var(--t-md);
	}
	.back:hover {
		color: var(--text);
		background: var(--hover);
	}
	.back:hover :global(.lucide) {
		transform: translateX(-2px);
	}
	.hright {
		margin-left: auto;
		display: flex;
		align-items: center;
		gap: var(--s3);
	}

	.title {
		padding: var(--s5) 0 var(--s4);
	}
	h1 {
		margin: 0;
		font-size: var(--t-2xl);
		font-weight: 600;
		letter-spacing: -0.01em;
	}
	.title p {
		margin: 6px 0 0;
		color: var(--muted);
		font-size: var(--t-md);
	}
	code {
		font-family: var(--mono);
		font-size: 0.92em;
		color: var(--text-2);
	}

	.files {
		display: flex;
		gap: 6px;
		overflow-x: auto;
		padding-bottom: var(--s3);
	}
	.files button {
		display: inline-flex;
		align-items: center;
		gap: 7px;
		height: 34px;
		padding: 0 12px;
		border: 1px solid var(--line);
		border-radius: var(--r-md);
		background: none;
		color: var(--text-2);
		font: var(--t-sm) var(--mono);
		white-space: nowrap;
		cursor: pointer;
	}
	.files button:hover {
		border-color: var(--line-2);
		color: var(--text);
	}
	.files button.on {
		border-color: var(--accent-line);
		background: var(--accent-bg);
		color: var(--text);
	}
	.dot {
		width: 7px;
		height: 7px;
		border-radius: 50%;
		background: var(--accent);
	}

	.work {
		display: grid;
		grid-template-columns: minmax(0, 1fr) 330px;
		gap: var(--s4);
		align-items: start;
	}
	.editor,
	.panel {
		background: var(--tile);
		border: 1px solid var(--line);
		border-radius: var(--r-lg);
	}
	.bar {
		display: flex;
		align-items: center;
		gap: var(--s3);
		flex-wrap: wrap;
		padding: 10px 12px 10px var(--s4);
		border-bottom: 1px solid var(--line);
	}
	.bar h2 {
		display: flex;
		align-items: center;
		gap: 8px;
		margin: 0;
		font-size: var(--t-base);
		font-weight: 600;
		min-width: 0;
	}
	.bar h2 > :global(.lucide:first-child) {
		color: var(--accent);
	}
	.path {
		font-family: var(--mono);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.chip {
		padding: 1px 8px;
		border-radius: 999px;
		border: 1px solid var(--line-2);
		color: var(--muted);
		font-size: var(--t-xs);
		font-weight: 500;
		white-space: nowrap;
	}
	.chip.warn {
		border-color: var(--warn-line);
		background: var(--warn-bg);
		color: var(--warn);
	}
	.tools {
		margin-left: auto;
		display: flex;
		gap: 6px;
	}
	.btn.sm {
		height: 36px;
		padding: 0 12px;
		font-size: var(--t-md);
	}
	.btn.sm:hover:not(:disabled) :global(.lucide) {
		transform: translateY(-1px);
	}

	.note {
		display: flex;
		align-items: flex-start;
		gap: 8px;
		margin: 0;
		padding: 9px var(--s4);
		font-size: var(--t-md);
		border-bottom: 1px solid var(--line);
	}
	.note :global(.lucide) {
		margin-top: 2px;
	}
	.note.ok {
		color: var(--text-2);
	}
	.note.ok :global(.lucide) {
		color: var(--ok);
	}
	.note.warn {
		background: var(--warn-bg);
	}
	.note.warn :global(.lucide) {
		color: var(--warn);
	}
	.note.bad {
		background: var(--down-bg);
		color: var(--text);
	}
	.note.bad :global(.lucide) {
		color: var(--down);
	}
	.link {
		margin-left: auto;
		border: 0;
		background: none;
		color: var(--accent);
		text-decoration: underline;
		cursor: pointer;
		white-space: nowrap;
	}

	.code {
		display: grid;
		grid-template-columns: auto 1fr;
		height: clamp(420px, calc(100vh - 330px), 900px);
		font: var(--t-md) / 1.6 var(--mono);
	}
	.gutter {
		overflow: hidden;
		padding: 12px 0;
		background: var(--raise);
		border-right: 1px solid var(--line);
		color: var(--faint);
		text-align: right;
		user-select: none;
		min-width: 48px;
	}
	.gutter span {
		display: block;
		padding: 0 10px 0 12px;
	}
	.gutter .err {
		color: var(--down);
		background: var(--down-bg);
		font-weight: 700;
	}
	.gutter .wrn {
		color: var(--warn);
		background: var(--warn-bg);
	}
	textarea {
		width: 100%;
		height: 100%;
		margin: 0;
		padding: 12px var(--s4);
		border: 0;
		resize: none;
		background: var(--bg);
		color: var(--text);
		font: inherit;
		tab-size: 2;
		white-space: pre;
		overflow: auto;
		outline: none;
	}
	textarea:focus-visible {
		box-shadow: inset 0 0 0 2px var(--accent-line);
	}
	.foot {
		display: flex;
		flex-wrap: wrap;
		gap: 6px var(--s4);
		margin: 0;
		padding: 8px var(--s4);
		border-top: 1px solid var(--line);
		color: var(--muted);
		font-size: var(--t-sm);
	}
	.foot kbd {
		padding: 1px 5px;
		font-size: 11.5px;
	}
	.foot .keys:first-of-type {
		margin-left: auto;
	}

	aside {
		display: flex;
		flex-direction: column;
		gap: var(--s4);
	}
	.p-h {
		display: flex;
		align-items: center;
		gap: 8px;
		padding: 12px var(--s4);
		border-bottom: 1px solid var(--line);
	}
	.p-h h2 {
		margin: 0;
		font-size: var(--t-base);
		font-weight: 600;
	}
	.p-h :global(.good) {
		color: var(--ok);
	}
	.p-h :global(.bad) {
		color: var(--down);
	}
	.p-h :global(.r),
	.p-h .r {
		margin-left: auto;
		color: var(--muted);
		font-size: var(--t-sm);
	}
	.p-b {
		padding: 12px var(--s4) var(--s4);
	}
	.small {
		margin: 0;
		font-size: var(--t-sm);
		color: var(--muted);
		line-height: 1.5;
	}
	.small.bad {
		color: var(--down);
		margin-bottom: 8px;
	}
	.problems {
		list-style: none;
		margin: 10px 0 0;
		padding: 0;
		display: flex;
		flex-direction: column;
		gap: 10px;
		max-height: 46vh;
		overflow: auto;
	}
	.problems li {
		display: flex;
		gap: 8px;
		font-size: var(--t-md);
		line-height: 1.45;
		color: var(--text-2);
	}
	.problems li > :global(.lucide) {
		margin-top: 3px;
	}
	.problems .error > :global(.lucide) {
		color: var(--down);
	}
	.problems .warning > :global(.lucide) {
		color: var(--warn);
	}
	.where {
		display: block;
		width: fit-content;
		margin-bottom: 2px;
		font: 600 var(--t-sm) var(--mono);
		color: var(--text);
	}
	button.where {
		padding: 0;
		border: 0;
		background: none;
		color: var(--accent);
		text-decoration: underline;
		text-underline-offset: 3px;
		cursor: pointer;
	}
	.backups {
		list-style: none;
		margin: 0 0 10px;
		padding: 0;
	}
	.backups li {
		display: flex;
		align-items: center;
		gap: var(--s3);
		padding: 8px 0;
		border-bottom: 1px solid var(--line);
	}
	.backups li div {
		flex: 1;
		min-width: 0;
		display: flex;
		flex-direction: column;
	}
	.backups b {
		font-weight: 600;
		font-size: var(--t-md);
	}
	.backups span {
		font-size: var(--t-sm);
		color: var(--muted);
	}

	.empty {
		margin: var(--s7) auto;
		max-width: 420px;
		text-align: center;
		display: flex;
		flex-direction: column;
		align-items: center;
		gap: var(--s3);
		color: var(--muted);
	}
	.empty h1 {
		color: var(--text);
	}

	.review {
		width: min(880px, calc(100vw - 32px));
		padding: var(--s5);
		background: var(--tile);
		color: var(--text);
		border: 1px solid var(--line-2);
		border-radius: var(--r-lg);
		box-shadow: 0 24px 64px rgba(0, 0, 0, 0.6);
	}
	.review[open] {
		animation: pop var(--fast) var(--ease);
	}
	.review::backdrop {
		background: rgba(0, 0, 0, 0.65);
	}
	@keyframes pop {
		from {
			opacity: 0;
			transform: translateY(6px) scale(0.98);
		}
	}
	.rv-head h2 {
		display: flex;
		align-items: center;
		gap: 10px;
		margin: 0;
		font-size: 20px;
		font-weight: 600;
		overflow-wrap: anywhere;
	}
	.rv-head h2 :global(.lucide) {
		color: var(--accent);
	}
	.rv-head p {
		margin: 6px 0 var(--s4);
		color: var(--muted);
		font-size: var(--t-md);
	}
	.plus {
		color: var(--ok);
		font-weight: 700;
	}
	.minus {
		color: var(--down);
		font-weight: 700;
	}
	.review .note {
		margin-top: var(--s3);
		border: 0;
		border-radius: var(--r-md);
	}
	.rv-actions {
		display: flex;
		justify-content: flex-end;
		gap: var(--s2);
		margin-top: var(--s4);
	}

	@media (max-width: 1000px) {
		.work {
			grid-template-columns: minmax(0, 1fr);
		}
	}
	@media (max-width: 760px) {
		.wrap {
			padding: var(--s4);
		}
		header {
			gap: var(--s3);
		}
		.tools {
			margin-left: 0;
			width: 100%;
		}
		.tools .btn {
			flex: 1;
			padding: 0 8px;
		}
		.code {
			height: 60vh;
			font-size: 13px;
		}
		.gutter {
			min-width: 38px;
		}
		.gutter span {
			padding: 0 6px 0 8px;
		}
		.foot .keys {
			display: none;
		}
		.rv-actions .btn {
			flex: 1;
		}
	}
	.short {
		display: none;
	}
	@media (max-width: 480px) {
		.tools .long {
			display: none;
		}
		.tools .short {
			display: inline;
		}
	}
	@media (max-width: 420px) {
		.brand b {
			display: none;
		}
	}
	@media (hover: none) {
		.foot .keys {
			display: none;
		}
	}
</style>
