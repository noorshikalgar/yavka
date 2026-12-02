<script lang="ts">
	// The perimeter scope: every checked service as a dot, swept by a slow
	// radar. A dot lights up as the line passes over it, then fades until the
	// next pass, like a real scope. Problems never fade away completely, and
	// only they get a name. Purely a picture: the same facts are in the
	// headline and the tiles, for screen readers too.
	import type { Service } from '#lib/dashboard.ts';
	import type { Status } from '#lib/health.ts';

	let { services, statuses, summary }: { services: Service[]; statuses: Map<string, Status>; summary: string } = $props();

	/** One turn of the sweep, in seconds. */
	const TURN = 6;
	let sweepEl = $state<HTMLDivElement>();

	const dots = $derived(
		services
			.filter((s) => s.checked)
			.map((s, i, all) => {
				// Golden angle: an even spread, the same place every time.
				const angle = (i * 137.508) % 360;
				const rad = angle * (Math.PI / 180);
				const r = 0.22 + 0.62 * Math.sqrt((i + 0.5) / Math.max(1, all.length));
				return {
					id: s.id,
					name: s.name,
					angle,
					state: statuses.get(s.id)?.state ?? 'pending',
					x: 50 + Math.sin(rad) * r * 48,
					y: 50 - Math.cos(rad) * r * 48
				};
			})
	);

	/** With many problems the names would pile up: then the legend's counts say it. */
	const MAX_LABELS = 4;
	const labelled = $derived(dots.filter((d) => d.state === 'down' || d.state === 'slow').length <= MAX_LABELS);

	/**
	 * Times a dot's flash to the moment the sweep reaches its angle. The
	 * sweep starts at 12 o'clock and turns clockwise, so a dot at `angle`
	 * degrees is reached `angle / 360` of a turn after each start. The dot's
	 * animation is pinned to the sweep's own start time, so the two stay in
	 * step however late the dot was added or the page was drawn.
	 */
	function inStep(node: HTMLElement, angle: number) {
		let tries = 0;
		const align = (a: number) => {
			const sweep = sweepEl?.getAnimations().find((x) => x instanceof CSSAnimation);
			const blip = node.getAnimations().find((x) => x instanceof CSSAnimation && x.animationName.endsWith('blip'));
			if (!sweep || !blip || sweep.startTime == null) {
				// Not drawn yet (or motion is reduced): try again next frame, a few times.
				if (tries++ < 30) requestAnimationFrame(() => align(a));
				return;
			}
			blip.startTime = Number(sweep.startTime) + (a / 360) * TURN * 1000;
		};
		requestAnimationFrame(() => align(angle));
		return { update: (a: number) => ((tries = 0), align(a)) };
	}
</script>

<div class="scope" role="img" aria-label={summary} style:--turn="{TURN}s">
	<svg viewBox="0 0 200 200" aria-hidden="true">
		<g class="rings">
			<circle cx="100" cy="100" r="99" />
			<circle cx="100" cy="100" r="66" />
			<circle cx="100" cy="100" r="33" />
		</g>
		<path class="ticks" d="M100 0v8M100 192v8M0 100h8M192 100h8" />
		<circle class="core" cx="100" cy="100" r="2.5" />
	</svg>
	<div class="sweep" aria-hidden="true" bind:this={sweepEl}></div>
	{#each dots as d (d.id)}
		<span class="dot {d.state}" style:left="{d.x}%" style:top="{d.y}%" title="{d.name}: {d.state}" use:inStep={d.angle}></span>
		{#if labelled && (d.state === 'down' || d.state === 'slow')}
			<span class="lbl {d.state}" style:left="{d.x}%" style:top="{d.y}%" aria-hidden="true">{d.name}</span>
		{/if}
	{/each}
</div>

<style>
	.scope {
		position: relative;
		width: 100%;
		max-width: 260px;
		aspect-ratio: 1;
	}
	svg {
		position: absolute;
		inset: 0;
		width: 100%;
		height: 100%;
	}
	.rings circle {
		fill: none;
		stroke: var(--line);
		stroke-width: 1;
	}
	.ticks {
		stroke: var(--line-2);
		stroke-width: 1;
	}
	.core {
		fill: var(--accent);
	}

	/* The sweep: a fading trail behind a bright leading edge at 12 o'clock,
	   turning clockwise. */
	.sweep {
		position: absolute;
		inset: 0;
		border-radius: 50%;
		background: conic-gradient(
			from 0deg,
			transparent 0 290deg,
			color-mix(in srgb, var(--accent) 6%, transparent) 330deg,
			color-mix(in srgb, var(--accent) 26%, transparent) 359deg,
			transparent 360deg
		);
		animation: turn var(--turn) linear infinite;
	}
	.sweep::after {
		content: '';
		position: absolute;
		left: 50%;
		top: 0;
		width: 1.5px;
		height: 50%;
		margin-left: -0.75px;
		background: linear-gradient(to bottom, var(--accent), color-mix(in srgb, var(--accent) 10%, transparent));
		box-shadow: 0 0 6px color-mix(in srgb, var(--accent) 60%, transparent);
	}
	@keyframes turn {
		to {
			transform: rotate(360deg);
		}
	}

	/* Dots flash when the line passes, then fade to their floor until the
	   next pass. Problems have a high floor, so they never vanish. */
	.dot {
		--c: var(--ok);
		--floor: 0.22;
		position: absolute;
		width: 7px;
		height: 7px;
		margin: -3.5px 0 0 -3.5px;
		border-radius: 50%;
		background: var(--c);
		opacity: var(--floor);
		animation: blip var(--turn) ease-out infinite;
	}
	@keyframes blip {
		0% {
			opacity: 1;
			transform: scale(1.45);
			box-shadow: 0 0 10px 2px var(--c);
		}
		6% {
			opacity: 1;
			transform: scale(1);
			box-shadow: 0 0 6px 1px var(--c);
		}
		70%,
		100% {
			opacity: var(--floor);
			transform: scale(1);
			box-shadow: 0 0 0 0 transparent;
		}
	}
	.dot.pending {
		--c: var(--faint);
		--floor: 0.18;
	}
	.dot.slow {
		--c: var(--warn);
		--floor: 0.55;
	}
	.dot.down {
		--c: var(--down);
		--floor: 0.7;
	}
	.dot.down::after {
		content: '';
		position: absolute;
		inset: -6px;
		border: 1.5px solid var(--down);
		border-radius: 50%;
		animation: ring 1.8s ease-out infinite;
	}
	@keyframes ring {
		from {
			transform: scale(0.3);
			opacity: 1;
		}
		to {
			transform: scale(2.2);
			opacity: 0;
		}
	}
	.lbl {
		position: absolute;
		transform: translate(10px, -50%);
		padding: 1px 5px;
		border-radius: 3px;
		background: var(--bg);
		font-size: var(--t-xs);
		font-weight: 600;
		white-space: nowrap;
		pointer-events: none;
	}
	.lbl.down {
		color: var(--down);
	}
	.lbl.slow {
		color: var(--warn);
	}

	@media (prefers-reduced-motion: reduce) {
		.sweep {
			animation: none;
			background: conic-gradient(from 300deg, transparent 0, color-mix(in srgb, var(--accent) 16%, transparent) 60deg, transparent 60.5deg);
		}
		.sweep::after {
			display: none;
		}
		.dot {
			animation: none;
			opacity: 0.85;
		}
	}
</style>
