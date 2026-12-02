import { describe, expect, it } from 'vitest';
import { resolveEntry, routeFor, safeNext, type Entry } from './session';
import { ApiError } from './api';

type Route = { status: number; body?: unknown; headers?: Record<string, string> };

function server(routes: Record<string, Route>): typeof fetch {
	return (async (input: RequestInfo | URL) => {
		const r = routes[String(input)];
		if (!r) throw new TypeError('Failed to fetch');
		return new Response(r.body === undefined ? null : JSON.stringify(r.body), { status: r.status, headers: r.headers });
	}) as typeof fetch;
}

const session = (body: unknown, status = 200) => server({ '/api/session': { status, body } });

describe('resolveEntry', () => {
	it('signed in', async () => {
		const e = await resolveEntry(session({ version: '0.2.0', needs_setup: false, user: { username: 'asha', is_admin: true } }));
		expect(e).toEqual({ kind: 'in', version: '0.2.0', me: { username: 'asha', is_admin: true } });
	});

	it('needs setup or sign-in', async () => {
		expect((await resolveEntry(session({ version: '1', needs_setup: true, user: null }))).kind).toBe('setup');
		expect((await resolveEntry(session({ version: '1', needs_setup: false, user: null }))).kind).toBe('login');
	});

	it('offline when the server is gone, broken or not Yavka', async () => {
		expect((await resolveEntry(server({}))).kind).toBe('offline');
		const broken = await resolveEntry(session({ error: 'internal', message: 'x' }, 500));
		expect(broken.kind).toBe('offline');
		if (broken.kind === 'offline') expect(broken.error).toBeInstanceOf(ApiError);
		expect((await resolveEntry(session({ hello: 'world' }))).kind).toBe('offline');
	});
});

describe('routeFor', () => {
	const setup: Entry = { kind: 'setup', version: '1' };
	const login: Entry = { kind: 'login', version: '1' };
	const inn: Entry = { kind: 'in', version: '1', me: { username: 'a', is_admin: true } };

	it('sends people to the right page', () => {
		expect(routeFor(setup, '/')).toBe('/setup');
		expect(routeFor(setup, '/setup')).toBeNull();
		expect(routeFor(login, '/')).toBe('/login');
		expect(routeFor(login, '/services/x', '?tab=1')).toBe('/login?next=%2Fservices%2Fx%3Ftab%3D1');
		expect(routeFor(login, '/setup')).toBe('/login');
		expect(routeFor(inn, '/login')).toBe('/');
		expect(routeFor(inn, '/setup')).toBe('/');
		expect(routeFor(inn, '/')).toBeNull();
	});
});

describe('safeNext', () => {
	it('only follows local paths', () => {
		expect(safeNext('/services/x?y=1')).toBe('/services/x?y=1');
		for (const bad of [null, '', 'https://evil.com', '//evil.com', '/\\evil.com', 'javascript:alert(1)']) {
			expect(safeNext(bad)).toBe('/');
		}
	});
});
