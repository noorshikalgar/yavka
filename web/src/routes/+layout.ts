// A single-page app: the browser renders everything, the server only sends data.
// Every navigation first works out where the visitor belongs.
import { redirect } from '@sveltejs/kit';
import { resolveEntry, routeFor } from '#lib/session.ts';
import type { LayoutLoad } from './$types';

export const ssr = false;
export const prerender = false;

export const load: LayoutLoad = async ({ url, fetch, depends }) => {
	depends('yavka:session');
	const entry = await resolveEntry(fetch);
	const to = routeFor(entry, url.pathname, url.search);
	if (to) redirect(307, to);
	return { entry };
};
