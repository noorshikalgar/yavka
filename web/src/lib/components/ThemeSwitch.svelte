<script lang="ts">
	import { Palette } from '@lucide/svelte';
	import { loadTheme, nextTheme, saveTheme, themeName, type ThemeId } from '#lib/theme.ts';
	import { typing } from '#lib/keys.ts';

	let theme = $state<ThemeId>(loadTheme());

	function cycle() {
		theme = nextTheme(theme);
		document.documentElement.dataset.theme = theme;
		saveTheme(theme);
	}

	// `t` switches the theme, unless a field or a dialog has the keys.
	function onKey(e: KeyboardEvent) {
		if (e.key !== 't' || e.ctrlKey || e.metaKey || e.altKey || typing(e.target)) return;
		if (document.querySelector('dialog[open]')) return;
		cycle();
	}

	const label = $derived(`Theme: ${themeName(theme)}. Switch to ${themeName(nextTheme(theme))}`);
</script>

<svelte:window onkeydown={onKey} />

<button class="ibtn" type="button" onclick={cycle} title={label} aria-label={label}>
	<Palette size={18} strokeWidth={1.75} />
	<span class="name">{themeName(theme)}</span>
</button>

<style>
	.ibtn {
		display: inline-flex;
		align-items: center;
		gap: var(--s2);
		height: 36px;
		padding: 0 var(--s3) 0 10px;
		border-radius: var(--r-md);
		border: 1px solid var(--line);
		background: none;
		color: var(--muted);
		font-size: var(--t-sm);
		cursor: pointer;
		transition:
			color var(--fast),
			border-color var(--fast),
			background var(--fast);
	}
	.ibtn:hover {
		color: var(--text);
		border-color: var(--line-2);
		background: var(--hover);
	}
	.ibtn:hover :global(.lucide) {
		transform: rotate(-18deg) scale(1.08);
		color: var(--accent);
	}
	@media (max-width: 560px) {
		.name {
			display: none;
		}
		.ibtn {
			width: 36px;
			padding: 0;
			justify-content: center;
		}
	}
</style>
