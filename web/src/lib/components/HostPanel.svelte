<script lang="ts">
	// The machine Yavka runs on: CPU, memory, disks, temperature and network.
	// Bars mark where they turn amber; the network graph covers 15 minutes.
	import { ArrowDown, ArrowUp, Clock, Cpu, HardDrive, Info, Layers, Network, Server, Thermometer, TriangleAlert } from '@lucide/svelte';
	import { bytes, mbps, ofTotal, seriesPath, uptime, type HostStats } from '#lib/host.ts';

	let { stats, error = null }: { stats: HostStats | null; error?: string | null } = $props();

	const w = $derived(stats?.warn ?? { cpu: 80, memory: 85, disk: 85, temp: 80 });
	const rx = $derived(stats?.history.rx ?? []);
	const tx = $derived(stats?.history.tx ?? []);
	const netMax = $derived(Math.max(1, ...rx.filter((v): v is number => v != null), ...tx.filter((v): v is number => v != null)) * 1.15);
	const rxPath = $derived(seriesPath(rx, netMax));
	const txPath = $derived(seriesPath(tx, netMax));
	const span = $derived.by(() => {
		const t = stats?.history.t ?? [];
		return t.length > 1 ? Math.round((t[t.length - 1] - t[0]) / 60) : 0;
	});
</script>

{#snippet bar(pct: number | null | undefined, warnAt: number, label: string)}
	<div
		class="bar"
		class:hot={pct != null && pct >= warnAt}
		role="meter"
		aria-label={label}
		aria-valuenow={pct == null ? undefined : Math.round(pct)}
		aria-valuemin={0}
		aria-valuemax={100}
	>
		<span style:width="{Math.min(100, pct ?? 0)}%"></span>
		<i style:left="{warnAt}%" title="Turns amber at {warnAt}%"></i>
	</div>
{/snippet}

{#if stats === null && error}
	<section class="panel" aria-labelledby="host-h">
		<div class="p-h"><Server size={17} strokeWidth={1.75} /><h2 id="host-h">Host</h2></div>
		<p class="na"><TriangleAlert size={16} strokeWidth={1.75} /><span>The host stats could not be read: {error} Yavka tries again when the live connection is back.</span></p>
	</section>
{:else if stats === null}
	<section class="panel" aria-busy="true" aria-label="Host">
		<div class="p-h"><Server size={17} strokeWidth={1.75} /><h2>Host</h2></div>
		<div class="p-b"><div class="sk"></div><div class="sk"></div><div class="sk short"></div></div>
	</section>
{:else if stats.show}
	<section class="panel" aria-labelledby="host-h">
		<div class="p-h">
			<Server size={17} strokeWidth={1.75} />
			<h2 id="host-h">{stats.name}</h2>
			{#if stats.uptime_s != null}<span class="r"><Clock size={14} strokeWidth={1.75} />Up {uptime(stats.uptime_s)}</span>{/if}
		</div>

		{#if !stats.available}
			<p class="na"><Info size={16} strokeWidth={1.75} /><span>{stats.reason}</span></p>
		{:else}
			<div class="p-b">
				{#if stats.cpu}
					{@const hot = (stats.cpu.pct ?? 0) >= w.cpu}
					<div class="metric" class:hot>
						<div class="m-top"><Cpu size={16} strokeWidth={1.75} /><span class="k">CPU</span><span class="v">{stats.cpu.pct == null ? '—' : `${Math.round(stats.cpu.pct)}%`}</span></div>
						{@render bar(stats.cpu.pct, w.cpu, 'CPU use')}
						<div class="m-sub">
							<span>{stats.cpu.cores} {stats.cpu.cores === 1 ? 'core' : 'cores'}{#if stats.cpu.load} · load {stats.cpu.load[0].toFixed(2)}{/if}</span>
							{#if hot}<span class="w"><TriangleAlert size={13} strokeWidth={2} />over {w.cpu}%</span>{/if}
						</div>
					</div>
				{/if}

				{#if stats.memory}
					{@const hot = stats.memory.pct >= w.memory}
					<div class="metric" class:hot>
						<div class="m-top"><Layers size={16} strokeWidth={1.75} /><span class="k">Memory</span><span class="v">{Math.round(stats.memory.pct)}%</span></div>
						{@render bar(stats.memory.pct, w.memory, 'Memory use')}
						<div class="m-sub">
							<span>{ofTotal(stats.memory.used, stats.memory.total)}</span>
							{#if hot}<span class="w"><TriangleAlert size={13} strokeWidth={2} />over {w.memory}%</span>{/if}
						</div>
					</div>
				{/if}

				{#each stats.disks as d (d.path)}
					{@const hot = (d.pct ?? 0) >= w.disk}
					<div class="metric" class:hot>
						<div class="m-top">
							<HardDrive size={16} strokeWidth={1.75} /><span class="k" title={d.path}>{d.name}</span>
							<span class="v">{d.pct == null ? '—' : `${Math.round(d.pct)}%`}</span>
						</div>
						{#if d.error}
							<p class="err" title={d.error}>{d.error}</p>
						{:else}
							{@render bar(d.pct, w.disk, `${d.name} disk use`)}
							<div class="m-sub">
								<span>{d.used != null && d.total != null ? ofTotal(d.used, d.total) : '—'}</span>
								{#if hot}<span class="w"><TriangleAlert size={13} strokeWidth={2} />over {w.disk}%</span>{/if}
							</div>
						{/if}
					</div>
				{/each}

				{#if stats.temp}
					{@const hot = stats.temp.celsius >= w.temp}
					<div class="metric" class:hot>
						<div class="m-top">
							<Thermometer size={16} strokeWidth={1.75} /><span class="k">Temperature</span>
							<span class="v">{Math.round(stats.temp.celsius)} °C</span>
						</div>
						{@render bar(stats.temp.celsius, w.temp, 'Temperature, out of 100 °C')}
						<div class="m-sub">
							<span>{stats.temp.label}</span>
							{#if hot}<span class="w"><TriangleAlert size={13} strokeWidth={2} />over {w.temp} °C</span>{:else}<span>warns at {w.temp} °C</span>{/if}
						</div>
					</div>
				{/if}

				{#if stats.network}
					<div class="net">
						<div class="net-h">
							<span class="k"><Network size={16} strokeWidth={1.75} />Network · {stats.network.iface}</span>
						</div>
						<div class="legend">
							<span class="in"><ArrowDown size={13} strokeWidth={2} />In <b>{mbps(stats.network.rx_bps)}</b> Mb/s</span>
							<span class="out"><ArrowUp size={13} strokeWidth={2} />Out <b>{mbps(stats.network.tx_bps)}</b> Mb/s</span>
						</div>
						<svg viewBox="0 0 300 52" preserveAspectRatio="none" role="img" aria-label="Network traffic over the last {span || 'few'} minutes">
							{#if rxPath}<path class="rx-a" d="{rxPath}L300,52L0,52Z" /><path class="rx" d={rxPath} />{/if}
							{#if txPath}<path class="tx" d={txPath} />{/if}
						</svg>
						<div class="axis"><span>{span ? `${span} min ago` : 'collecting…'}</span><span>now</span></div>
						{#if !stats.network.host_view}
							<p class="hint">
								<Info size={14} strokeWidth={1.75} />
								<span>This is the container's own traffic. For the host's, mount <code>/proc:/host/proc:ro</code> and set <code>YAVKA_HOST_PROC=/host/proc</code>.</span>
							</p>
						{/if}
					</div>
				{/if}
			</div>
		{/if}
	</section>
{/if}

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
	h2 {
		margin: 0;
		font-size: var(--t-sm);
		font-weight: 700;
		letter-spacing: 0.1em;
		text-transform: uppercase;
		color: var(--text-2);
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.r {
		margin-left: auto;
		display: flex;
		align-items: center;
		gap: 6px;
		font-size: var(--t-sm);
		color: var(--muted);
		white-space: nowrap;
	}
	.r :global(.lucide) {
		color: var(--faint);
	}
	.p-b {
		padding: 14px var(--s4) var(--s4);
	}
	.metric {
		padding: 4px 0 12px;
	}
	.m-top {
		display: flex;
		align-items: center;
		gap: var(--s2);
		color: var(--muted);
	}
	.metric:hover .m-top :global(.lucide) {
		transform: scale(1.15);
		color: var(--text);
	}
	.k {
		font-size: var(--t-md);
		color: var(--text-2);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.v {
		margin-left: auto;
		font: 600 var(--t-base) var(--mono);
		color: var(--text);
		white-space: nowrap;
	}
	.metric.hot .v {
		color: var(--warn);
	}
	.bar {
		position: relative;
		height: 6px;
		margin: 7px 0 5px;
		background: var(--raise);
		border: 1px solid var(--line);
		border-radius: 3px;
		overflow: hidden;
	}
	.bar span {
		position: absolute;
		inset: 0 auto 0 0;
		background: var(--text-2);
		border-radius: 3px;
		transition: width 1s var(--ease);
	}
	.bar.hot span {
		background: var(--warn);
	}
	.bar i {
		position: absolute;
		top: 0;
		bottom: 0;
		width: 2px;
		background: var(--bg);
	}
	.m-sub {
		display: flex;
		justify-content: space-between;
		gap: var(--s2);
		font-size: var(--t-sm);
		color: var(--faint);
	}
	.w {
		display: flex;
		align-items: center;
		gap: 5px;
		color: var(--warn);
		white-space: nowrap;
	}
	.err {
		margin: 6px 0 0;
		font-size: var(--t-sm);
		color: var(--down);
		overflow-wrap: anywhere;
	}
	.net {
		margin-top: 6px;
		padding-top: 14px;
		border-top: 1px solid var(--line);
	}
	.net-h .k {
		display: flex;
		align-items: center;
		gap: var(--s2);
	}
	.net-h :global(.lucide) {
		color: var(--muted);
	}
	.legend {
		display: flex;
		gap: 14px;
		margin: 6px 0 8px;
		font-size: var(--t-sm);
		color: var(--muted);
	}
	.legend span {
		display: flex;
		align-items: center;
		gap: 5px;
	}
	.legend b {
		font: 600 var(--t-md) var(--mono);
		color: var(--text);
	}
	.legend .in :global(.lucide) {
		color: var(--text);
	}
	.legend .out :global(.lucide) {
		color: var(--second);
	}
	svg {
		display: block;
		width: 100%;
		height: 52px;
	}
	.rx {
		fill: none;
		stroke: var(--text);
		stroke-width: 1.6;
		vector-effect: non-scaling-stroke;
	}
	.rx-a {
		fill: color-mix(in srgb, var(--text) 5%, transparent);
	}
	.tx {
		fill: none;
		stroke: var(--second);
		stroke-width: 1.4;
		stroke-dasharray: 4 3;
		vector-effect: non-scaling-stroke;
	}
	.axis {
		display: flex;
		justify-content: space-between;
		margin-top: 4px;
		font-size: var(--t-xs);
		color: var(--faint);
	}
	.hint,
	.na {
		display: flex;
		gap: var(--s2);
		align-items: flex-start;
		margin: var(--s3) 0 0;
		font-size: var(--t-sm);
		line-height: 1.45;
		color: var(--muted);
	}
	.na {
		margin: 0;
		padding: 14px var(--s4);
	}
	.hint :global(.lucide),
	.na :global(.lucide) {
		flex: none;
		margin-top: 2px;
		color: var(--faint);
	}
	code {
		font-family: var(--mono);
		font-size: 0.95em;
		color: var(--second);
		overflow-wrap: anywhere;
	}
	.sk {
		height: 26px;
		margin-bottom: 12px;
		border-radius: var(--r-sm);
		background: linear-gradient(90deg, var(--raise), var(--hover), var(--raise));
		background-size: 200% 100%;
		animation: shimmer 1.4s linear infinite;
	}
	.sk.short {
		width: 60%;
	}
	@keyframes shimmer {
		to {
			background-position: -200% 0;
		}
	}
</style>
