// What to say when the page may be out of date: the live stream dropped,
// the dashboard could not be refreshed, or the health status could not be read.
import { clock, duration } from './health.ts';

export type StaleInput = {
	connection: 'connecting' | 'live' | 'reconnecting';
	downSince: number | null;
	now: number;
	/** The dashboard refresh failed; the page shows the last one that loaded. */
	refreshError: string | null;
	statusError: string | null;
};
export type StaleNote = { title: string; detail: string };

/** A short drop is normal (a restart, a network blip): only say so after this long. */
export const GRACE_S = 10;

export function staleNote(i: StaleInput): StaleNote | null {
	const down = i.connection === 'reconnecting' && i.downSince != null && i.now - i.downSince >= GRACE_S;
	if (down) {
		return {
			title: `Live updates stopped ${duration(i.now - i.downSince!)} ago`,
			detail: `Yavka cannot be reached, so what you see is from ${clock(i.downSince!, i.now)}. It reconnects on its own.`
		};
	}
	if (i.refreshError) {
		return { title: 'The dashboard could not be refreshed', detail: `${i.refreshError} This is the last version that loaded.` };
	}
	if (i.statusError) {
		return { title: 'The health status could not be read', detail: `${i.statusError} Trying again every 15 s.` };
	}
	return null;
}
