<script lang="ts">
	// The name as a wordmark: ЯВКА, the Russian word, in Unbounded's wide
	// constructivist capitals. Only these four letters use the font (its
	// Cyrillic part, 13 KB); screen readers hear "Yavka".
	import '@fontsource/unbounded/cyrillic-700.css';

	let { size = 16 }: { size?: number } = $props();
</script>

<span class="wm" style:font-size="{size}px"><span aria-hidden="true" lang="ru">ЯВКА</span><span class="sr-only">Yavka</span></span>

<style>
	.wm {
		font-family: 'Unbounded', var(--sans);
		font-weight: 700;
		letter-spacing: 0.08em;
		line-height: 1;
		color: var(--text);
		white-space: nowrap;
	}
</style>
