// Widgets: a few numbers from each app's own API, read by the server.
// The browser never talks to the apps and never sees their keys.
import { getJson } from './api.ts';
import { duration } from './health.ts';

export type Tone = 'good' | 'warn' | 'bad';
export type WidgetField = { label: string; value: string; tone: Tone | null };
export type WidgetState = {
	id: string;
	kind: string;
	fields: WidgetField[];
	/** When the numbers were read (seconds since 1970). */
	read_at: number | null;
	error: string | null;
	failed_at: number | null;
};

export const fetchWidgets = (fetcher?: typeof fetch) => getJson<{ widgets: WidgetState[] }>('/api/widgets', { fetcher });

export const APP_NAMES: Record<string, string> = {
	sonarr: 'Sonarr',
	radarr: 'Radarr',
	jellyfin: 'Jellyfin',
	pihole: 'Pi-hole',
	adguard: 'AdGuard Home',
	portainer: 'Portainer',
	uptimekuma: 'Uptime Kuma',
	homeassistant: 'Home Assistant',
	proxmox: 'Proxmox',
	truenas: 'TrueNAS'
};

export const appName = (kind: string) => APP_NAMES[kind] ?? kind;

/** What the tile says under failed numbers: the reason, and how old the numbers are. */
export function widgetNote(w: WidgetState, now: number): { reason: string; age: string | null } | null {
	if (!w.error) return null;
	const age = w.fields.length && w.read_at ? `These numbers are from ${duration(Math.max(0, now - w.read_at))} ago.` : null;
	return { reason: w.error, age };
}
