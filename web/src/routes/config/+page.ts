import { ApiError } from '#lib/api.ts';
import { configApi, type Overview } from '#lib/config.ts';
import { fetchDashboard } from '#lib/dashboard.ts';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ parent, url }) => {
	const { entry } = await parent();
	const none = { overview: null as Overview | null, groups: [] as string[], loadError: null as string | null, want: null as string | null };
	if (entry.kind !== 'in') return none;
	if (!entry.me.is_admin) return { ...none, loadError: 'Only an admin can see and change the config.' };
	try {
		const [overview, dash] = await Promise.all([configApi.overview(), fetchDashboard().catch(() => null)]);
		const groups = (dash?.groups ?? []).map((g) => g.name);
		const want = url.searchParams.get('file');
		return { overview, groups, loadError: null, want };
	} catch (e) {
		return { ...none, loadError: e instanceof ApiError ? e.message : 'Could not load the config.' };
	}
};
