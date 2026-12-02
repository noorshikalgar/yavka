<script lang="ts">
	import '@fontsource-variable/atkinson-hyperlegible-next';
	import '@fontsource-variable/atkinson-hyperlegible-mono';
	import '../app.css';
	import { invalidate } from '$app/navigation';
	import Offline from '#lib/components/Offline.svelte';

	let { data, children } = $props();
</script>

{#if data.entry.kind === 'offline'}
	<Offline error={data.entry.error} onback={() => invalidate('yavka:session')} />
{:else}
	{@render children()}
{/if}
