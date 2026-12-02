// Where a visitor belongs: setup, sign-in, the dashboard, or an offline screen.

import { ApiError, auth, type Me } from './api.ts';

export type Entry =
	| { kind: 'offline'; error: ApiError }
	| { kind: 'setup'; version: string }
	| { kind: 'login'; version: string }
	| { kind: 'in'; version: string; me: Me };

type Fetch = typeof fetch;

/** One request to /api/session decides it. */
export async function resolveEntry(fetcher: Fetch = fetch): Promise<Entry> {
	try {
		const s = await auth.session({ fetcher });
		if (typeof s?.version !== 'string' || typeof s.needs_setup !== 'boolean') {
			throw new ApiError('bad_response', 'The server answered, but not like Yavka does.');
		}
		if (s.user) return { kind: 'in', version: s.version, me: s.user };
		return { kind: s.needs_setup ? 'setup' : 'login', version: s.version };
	} catch (e) {
		return { kind: 'offline', error: e instanceof ApiError ? e : new ApiError('offline', 'Cannot reach the Yavka server.') };
	}
}

/** Where to go for an entry, or null to stay. Keeps `next` only for local paths. */
export function routeFor(entry: Entry, path: string, search = ''): string | null {
	if (entry.kind === 'offline') return null;
	if (entry.kind === 'setup') return path === '/setup' ? null : '/setup';
	if (entry.kind === 'login') {
		if (path === '/login') return null;
		const back = path + search;
		return back === '/' || path === '/setup' ? '/login' : `/login?next=${encodeURIComponent(back)}`;
	}
	return path === '/login' || path === '/setup' ? '/' : null;
}

/** A `next` value is only followed when it is a path on this site. */
export function safeNext(next: string | null): string {
	if (!next || !next.startsWith('/') || next.startsWith('//') || next.startsWith('/\\')) return '/';
	return next;
}
