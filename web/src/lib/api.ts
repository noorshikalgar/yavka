// Talking to the Yavka server. Every failure becomes an ApiError with a
// message a person can act on.

export type Health = { status: 'ok'; version: string };
export type Me = { username: string; is_admin: boolean };

export type ApiErrorKind = 'offline' | 'timeout' | 'http' | 'bad_response';

export class ApiError extends Error {
	constructor(
		readonly kind: ApiErrorKind,
		message: string,
		readonly status?: number,
		/** The server's error code, e.g. `unauthorized`, `too_many_requests`. */
		readonly code?: string,
		/** Seconds to wait, from Retry-After. */
		readonly retryAfter?: number,
		/** The whole JSON answer, for errors that carry details. */
		readonly body?: unknown
	) {
		super(message);
		this.name = 'ApiError';
	}
}

type Fetch = typeof fetch;
type Opts = { fetcher?: Fetch; timeoutMs?: number };

async function request<T>(method: string, path: string, body: unknown, opts: Opts = {}): Promise<T> {
	const { fetcher = fetch, timeoutMs = 8000 } = opts;
	const ctrl = new AbortController();
	const timer = setTimeout(() => ctrl.abort(), timeoutMs);
	let res: Response;
	try {
		res = await fetcher(path, {
			method,
			headers: body === undefined ? { accept: 'application/json' } : { accept: 'application/json', 'content-type': 'application/json' },
			body: body === undefined ? undefined : JSON.stringify(body),
			signal: ctrl.signal,
			credentials: 'same-origin'
		});
	} catch {
		if (ctrl.signal.aborted) throw new ApiError('timeout', `The server did not answer within ${timeoutMs / 1000} s.`);
		throw new ApiError('offline', 'Cannot reach the Yavka server.');
	} finally {
		clearTimeout(timer);
	}
	if (res.status === 204) return undefined as T;
	let data: unknown;
	try {
		data = await res.json();
	} catch {
		if (!res.ok) throw new ApiError('http', `The server answered with HTTP ${res.status}.`, res.status);
		throw new ApiError('bad_response', 'The server sent something that is not JSON.');
	}
	if (!res.ok) {
		const d = (data ?? {}) as { error?: string; message?: string };
		const retry = Number(res.headers.get('retry-after'));
		throw new ApiError(
			'http',
			d.message ?? `The server answered with HTTP ${res.status}.`,
			res.status,
			d.error,
			Number.isFinite(retry) && retry > 0 ? retry : undefined,
			data
		);
	}
	return data as T;
}

export const getJson = <T>(path: string, opts?: Opts) => request<T>('GET', path, undefined, opts);
export const postJson = <T>(path: string, body: unknown, opts?: Opts) => request<T>('POST', path, body ?? {}, opts);
export const putJson = <T>(path: string, body: unknown, opts?: Opts) => request<T>('PUT', path, body ?? {}, opts);

export async function getHealth(opts?: Opts): Promise<Health> {
	const h = await getJson<Partial<Health>>('/api/health', opts);
	if (h?.status !== 'ok' || typeof h.version !== 'string') {
		throw new ApiError('bad_response', 'The server answered, but not like Yavka does.');
	}
	return { status: 'ok', version: h.version };
}

export const isUnauthorized = (e: unknown) => e instanceof ApiError && e.status === 401;

export type SessionInfo = { version: string; needs_setup: boolean; user: Me | null };

export const auth = {
	session: (opts?: Opts) => getJson<SessionInfo>('/api/session', opts),
	setupStatus: (opts?: Opts) => getJson<{ needs_setup: boolean }>('/api/setup', opts),
	setup: (b: { setup_code: string; username: string; password: string }) => postJson<Me>('/api/setup', b),
	login: (b: { username: string; password: string }) => postJson<Me>('/api/auth/login', b),
	logout: () => postJson<void>('/api/auth/logout', {}),
	me: (opts?: Opts) => getJson<Me>('/api/auth/me', opts),
	changePassword: (b: { current_password: string; new_password: string }) =>
		postJson<{ other_sessions_ended: number }>('/api/auth/password', b)
};
