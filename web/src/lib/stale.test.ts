import { describe, expect, it } from 'vitest';
import { staleNote } from './stale.ts';

const base = { connection: 'live' as const, downSince: null, now: 1_000_000, refreshError: null, statusError: null };

describe('stale notes', () => {
	it('says nothing while all is well, or right after a drop', () => {
		expect(staleNote(base)).toBeNull();
		expect(staleNote({ ...base, connection: 'reconnecting', downSince: base.now - 4 })).toBeNull();
	});
	it('says when live updates stopped', () => {
		const n = staleNote({ ...base, connection: 'reconnecting', downSince: base.now - 75 })!;
		expect(n.title).toBe('Live updates stopped 1 min 15 s ago');
		expect(n.detail).toContain('reconnects on its own');
	});
	it('explains a failed refresh, then a failed status', () => {
		expect(staleNote({ ...base, refreshError: 'No answer.' })!.detail).toBe('No answer. This is the last version that loaded.');
		expect(staleNote({ ...base, statusError: 'HTTP 502.' })!.title).toBe('The health status could not be read');
	});
	it('puts a dropped stream first', () => {
		const n = staleNote({ ...base, connection: 'reconnecting', downSince: base.now - 30, refreshError: 'x', statusError: 'y' })!;
		expect(n.title).toContain('Live updates stopped');
	});
});
