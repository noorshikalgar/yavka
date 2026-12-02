import { describe, expect, it } from 'vitest';
import { ApiError, getHealth } from './api';

const json = (body: unknown, status = 200) =>
	(async () => new Response(JSON.stringify(body), { status, headers: { 'content-type': 'application/json' } })) as typeof fetch;

async function errorOf(p: Promise<unknown>): Promise<ApiError> {
	try {
		await p;
	} catch (e) {
		expect(e).toBeInstanceOf(ApiError);
		return e as ApiError;
	}
	throw new Error('expected an error');
}

describe('getHealth', () => {
	it('returns the version', async () => {
		expect(await getHealth({ fetcher: json({ status: 'ok', version: '0.1.0' }) })).toEqual({ status: 'ok', version: '0.1.0' });
	});

	it('explains when the server is unreachable', async () => {
		const e = await errorOf(getHealth({ fetcher: (async () => { throw new TypeError('Failed to fetch'); }) as typeof fetch }));
		expect(e.kind).toBe('offline');
		expect(e.message).toMatch(/Cannot reach/);
	});

	it('times out', async () => {
		const hang = ((_: unknown, init?: RequestInit) =>
			new Promise((_, reject) => init?.signal?.addEventListener('abort', () => reject(new DOMException('aborted', 'AbortError'))))) as typeof fetch;
		const e = await errorOf(getHealth({ fetcher: hang, timeoutMs: 20 }));
		expect(e.kind).toBe('timeout');
	});

	it('reports HTTP errors with the status', async () => {
		const e = await errorOf(getHealth({ fetcher: json({ error: 'x' }, 502) }));
		expect(e.kind).toBe('http');
		expect(e.status).toBe(502);
	});

	it('rejects a server that is not Yavka', async () => {
		expect((await errorOf(getHealth({ fetcher: json({ hello: 'world' }) }))).kind).toBe('bad_response');
		const html = (async () => new Response('<html></html>', { status: 200 })) as typeof fetch;
		expect((await errorOf(getHealth({ fetcher: html }))).kind).toBe('bad_response');
	});
});
