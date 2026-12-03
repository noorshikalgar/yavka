<script lang="ts">
	// The name as a wordmark: YAVKA in Russo One, a typeface drawn in the
	// style of Soviet constructivist lettering. Latin letters only (its Latin
	// subset, 12 KB); the text is "Yavka", shown in capitals, so screen
	// readers say the word rather than spell it.
	import '@fontsource/russo-one/latin-400.css';

	let { size = 16 }: { size?: number } = $props();
</script>

<span class="wm" style:font-size="{size}px">Yavka</span>

<style>
	.wm {
		font-family: 'Russo One', var(--sans);
		font-weight: 400;
		text-transform: uppercase;
		letter-spacing: 0.1em;
		line-height: 1;
		color: var(--text);
		white-space: nowrap;
	}
</style>
