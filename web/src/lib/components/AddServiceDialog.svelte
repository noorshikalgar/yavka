<script lang="ts">
	// "Add a service": a short form whose answer is written into the config
	// text in the editor. Nothing is saved until the admin reviews it.
	import { Plus, X } from '@lucide/svelte';
	import type { NewService } from '#lib/config.ts';

	let {
		open = $bindable(false),
		groups,
		initial,
		onadd
	}: {
		open?: boolean;
		groups: string[];
		initial: Partial<NewService>;
		/** Returns an error to show, or null when the service was added. */
		onadd: (s: NewService) => string | null;
	} = $props();

	let dialog = $state<HTMLDialogElement>();
	let form = $state<NewService>({ group: '', name: '', url: '' });
	let error = $state('');
	let nameEl = $state<HTMLInputElement>();

	$effect(() => {
		if (!dialog) return;
		if (open && !dialog.open) {
			form = { group: initial.group ?? groups[0] ?? '', name: '', url: '', icon: '', description: '', container: '', ...initial };
			error = '';
			dialog.showModal();
			queueMicrotask(() => nameEl?.focus());
		} else if (!open && dialog.open) dialog.close();
	});

	const urlOk = (u: string) => {
		try {
			const p = new URL(u.trim());
			return p.protocol === 'http:' || p.protocol === 'https:';
		} catch {
			return false;
		}
	};

	function submit(e: SubmitEvent) {
		e.preventDefault();
		if (!form.name.trim()) return (error = 'Give the service a name.');
		if (!urlOk(form.url)) return (error = 'The address must start with http:// or https://, like http://jellyfin.lan:8096.');
		if (!form.group.trim()) return (error = 'Pick a group, or type a new one.');
		const why = onadd(form);
		if (why) error = why;
		else open = false;
	}
</script>

<dialog bind:this={dialog} onclose={() => (open = false)} aria-labelledby="add-h">
	<form onsubmit={submit} novalidate>
		<div class="head">
			<h2 id="add-h"><Plus size={20} strokeWidth={1.75} />Add a service</h2>
			<button class="x" type="button" onclick={() => (open = false)} aria-label="Close"><X size={18} strokeWidth={1.75} /></button>
		</div>
		<p class="lede">It is written into the file in the editor. You see the change before it is saved.</p>

		<div class="grid">
			<label class="field">
				<span class="label">Name</span>
				<input class="input" bind:this={nameEl} bind:value={form.name} placeholder="Jellyfin" autocomplete="off" />
			</label>
			<label class="field">
				<span class="label">Group</span>
				<input class="input" bind:value={form.group} list="add-groups" placeholder="Media" autocomplete="off" />
				<datalist id="add-groups">
					{#each groups as g (g)}<option value={g}></option>{/each}
				</datalist>
			</label>
			<label class="field wide">
				<span class="label">Address</span>
				<input class="input" bind:value={form.url} type="url" placeholder="http://jellyfin.lan:8096" autocomplete="off" spellcheck="false" />
			</label>
			<label class="field">
				<span class="label">Icon <span class="opt">optional</span></span>
				<input class="input" bind:value={form.icon} placeholder="film" autocomplete="off" spellcheck="false" />
				<span class="hint">A Lucide icon name. Left out, Yavka guesses from the name.</span>
			</label>
			<label class="field">
				<span class="label">Container <span class="opt">optional</span></span>
				<input class="input" bind:value={form.container} placeholder="jellyfin" autocomplete="off" spellcheck="false" />
				<span class="hint">Check it by its Docker container instead of the address.</span>
			</label>
			<label class="field wide">
				<span class="label">Description <span class="opt">optional</span></span>
				<input class="input" bind:value={form.description} placeholder="Films and shows" autocomplete="off" />
			</label>
		</div>

		{#if error}<p class="field-error" role="alert">{error}</p>{/if}

		<div class="actions">
			<button class="btn" type="button" onclick={() => (open = false)}>Cancel</button>
			<button class="btn btn-primary" type="submit"><Plus size={17} strokeWidth={2} />Add to the file</button>
		</div>
	</form>
</dialog>

<style>
	dialog {
		width: min(620px, calc(100vw - 32px));
		padding: var(--s5);
		background: var(--tile);
		color: var(--text);
		border: 1px solid var(--line-2);
		border-radius: var(--r-lg);
		box-shadow: 0 24px 64px rgba(0, 0, 0, 0.6);
	}
	dialog[open] {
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
		align-items: center;
		justify-content: space-between;
	}
	h2 {
		display: flex;
		align-items: center;
		gap: 10px;
		margin: 0;
		font-size: 20px;
		font-weight: 600;
	}
	h2 :global(.lucide) {
		color: var(--accent);
	}
	.x {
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
	.lede {
		margin: 6px 0 var(--s4);
		color: var(--muted);
		font-size: var(--t-md);
	}
	.grid {
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: var(--s4);
	}
	.wide {
		grid-column: 1 / -1;
	}
	.opt {
		font-weight: 400;
		color: var(--faint);
		font-size: var(--t-sm);
		margin-left: 4px;
	}
	.field-error {
		margin: var(--s4) 0 0;
	}
	.actions {
		display: flex;
		justify-content: flex-end;
		gap: var(--s2);
		margin-top: var(--s5);
	}
	@media (max-width: 560px) {
		.grid {
			grid-template-columns: 1fr;
		}
		.actions .btn {
			flex: 1;
		}
	}
</style>
