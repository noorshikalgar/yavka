import { ApiError, isUnauthorized } from '#lib/api.ts';
import { fetchDashboard, type Dashboard } from '#lib/dashboard.ts';
import { fetchEvents, fetchStatus } from '#lib/health.ts';
import type { LiveSeed } from '#lib/live.svelte.ts';
import { fetchWidgets } from '#lib/widgets.ts';
import type { PageLoad } from './$types';

const none: LiveSeed = { status: null, events: null, widgets: null };

export const load: PageLoad = async ({ fetch, depends, parent }) => {
	depends('yavka:dashboard');
	const { entry } = await parent();
	if (entry.kind !== 'in') return { dashboard: null as Dashboard | null, loadError: null as string | null, signedOut: false, seed: none };
	// Health, activity and widget numbers come with the first paint, so the page
	// does not jump when they arrive a moment later. They are optional: the live
	// stream fills them in if these reads fail.
	const optional = <T>(p: Promise<T>) => p.catch(() => null);
	try {
		const [dashboard, status, events, widgets] = await Promise.all([
			fetchDashboard(fetch),
			optional(fetchStatus(fetch)),
			optional(fetchEvents(100, fetch)),
			optional(fetchWidgets(fetch))
		]);
		return { dashboard, loadError: null, signedOut: false, seed: { status, events: events?.events ?? null, widgets: widgets?.widgets ?? null } };
	} catch (e) {
		return {
			dashboard: null,
			loadError: e instanceof ApiError ? e.message : 'Could not load the dashboard.',
			signedOut: isUnauthorized(e),
			seed: none
		};
	}
};
