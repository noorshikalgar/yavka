import { ApiError, isUnauthorized } from '#lib/api.ts';
import { fetchDashboard, type Dashboard } from '#lib/dashboard.ts';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, depends, parent }) => {
	depends('yavka:dashboard');
	const { entry } = await parent();
	if (entry.kind !== 'in') return { dashboard: null as Dashboard | null, loadError: null as string | null, signedOut: false };
	try {
		return { dashboard: await fetchDashboard(fetch), loadError: null, signedOut: false };
	} catch (e) {
		return {
			dashboard: null,
			loadError: e instanceof ApiError ? e.message : 'Could not load the dashboard.',
			signedOut: isUnauthorized(e)
		};
	}
};
