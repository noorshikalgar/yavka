// Talking to the Yavka server.

export type Health = { status: 'ok'; version: string };

export type ApiErrorKind = 'offline' | 'timeout' | 'http' | 'bad_response';

export class ApiError extends Error {
	constructor(
		readonly kind: ApiErrorKind,
		message: string,
		readonly status?: number
	) {
		super(message);
		this.name = 'ApiError';
	}
}

type Fetch = typeof fetch;

/** GET a JSON endpoint with a timeout, turning every failure into an ApiError with a plain message. */
export async function getJson<T>(path: string, opts: { fetcher?: Fetch; timeoutMs?: number } = {}): Promise<T> {
	const { fetcher = fetch, timeoutMs = 5000 } = opts;
	const ctrl = new AbortController();
	const timer = setTimeout(() => ctrl.abort(), timeoutMs);
	let res: Response;
	try {
		res = await fetcher(path, { headers: { accept: 'application/json' }, signal: ctrl.signal, credentials: 'same-origin' });
	} catch (e) {
		if (ctrl.signal.aborted) throw new ApiError('timeout', `The server did not answer within ${timeoutMs / 1000} s.`);
		throw new ApiError('offline', 'Cannot reach the Yavka server.');
	} finally {
		clearTimeout(timer);
	}
	if (!res.ok) throw new ApiError('http', `The server answered with HTTP ${res.status}.`, res.status);
	try {
		return (await res.json()) as T;
	} catch {
		throw new ApiError('bad_response', 'The server sent something that is not JSON.');
	}
}

export async function getHealth(opts?: { fetcher?: Fetch; timeoutMs?: number }): Promise<Health> {
	const h = await getJson<Partial<Health>>('/api/health', opts);
	if (h?.status !== 'ok' || typeof h.version !== 'string') {
		throw new ApiError('bad_response', 'The server answered, but not like Yavka does.');
	}
	return { status: 'ok', version: h.version };
}
