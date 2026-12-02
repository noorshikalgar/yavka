<script lang="ts">
	// Yavka's mark: a keyhole inside an open ring. Original artwork.
	let { size = 28 }: { size?: number } = $props();
</script>

<svg class="mark" width={size} height={size} viewBox="0 0 28 28" aria-hidden="true">
	<path d="M14 2.5a11.5 11.5 0 1 1-11.2 8.9" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" />
	<circle cx="14" cy="12.2" r="2.6" fill="currentColor" />
	<path d="M12.6 13.6h2.8l1 5.4h-4.8z" fill="currentColor" />
</svg>

<style>
	.mark {
		color: var(--accent);
		flex: none;
		transition: transform var(--slow) var(--ease);
	}
</style>
