// The dashboard as the server serves it, and searching it.
import { getJson } from './api.ts';

export type Service = {
	id: string;
	name: string;
	url: string;
	host: string;
	icon: string | null;
	description: string | null;
	tags: string[];
	/** Whether the server checks this service. */
	checked: boolean;
	/** The container whose Docker labels made this tile. */
	container?: string | null;
	/** A published port; the browser makes the link when `url` is empty. */
	port?: number | null;
	/** The app whose numbers the tile shows (see widgets.ts). */
	widget?: string | null;
};
export type Group = { id: string; name: string; icon: string | null; services: Service[] };
export type Link = { id: string; name: string; url: string; host: string; icon: string | null };
export type Problem = {
	severity: 'error' | 'warning';
	message: string;
	file: string | null;
	line: number | null;
	column: number | null;
};
export type Dashboard = {
	revision: number;
	title: string;
	groups: Group[];
	bookmarks: Link[];
	config: {
		file?: string;
		files?: number;
		loaded_at: number | null;
		errors: Problem[];
		warnings: Problem[];
	};
};

export const fetchDashboard = (fetcher?: typeof fetch) => getJson<Dashboard>('/api/dashboard', { fetcher });

export const serviceCount = (groups: Group[]) => groups.reduce((n, g) => n + g.services.length, 0);

/** The words a state can be found by: "down" finds every down service. */
const STATE_WORDS: Record<string, string> = { up: 'up online', slow: 'slow', down: 'down offline', pending: 'checking pending' };

/**
 * Every word must match something: name, host, group, description, tag,
 * container, or (with `stateOf`) the state, like "down" or "slow".
 */
export function filterGroups(groups: Group[], query: string, stateOf?: (id: string) => string | undefined): Group[] {
	const words = query.toLowerCase().split(/\s+/).filter(Boolean);
	if (!words.length) return groups;
	return groups
		.map((g) => ({
			...g,
			services: g.services.filter((s) => {
				const state = s.checked ? (STATE_WORDS[stateOf?.(s.id) ?? ''] ?? '') : 'unchecked';
				const hay = [s.name, s.host, g.name, s.description ?? '', s.container ?? '', ...s.tags, state].join(' ').toLowerCase();
				return words.every((w) => hay.includes(w));
			})
		}))
		.filter((g) => g.services.length > 0);
}

/** Bookmarks whose name or host has every word. */
export function filterLinks(links: Link[], query: string): Link[] {
	const words = query.toLowerCase().split(/\s+/).filter(Boolean);
	if (!words.length) return links;
	return links.filter((l) => words.every((w) => `${l.name} ${l.host}`.toLowerCase().includes(w)));
}

/** "config.yml, line 3, column 5" */
export function where(p: Problem): string {
	const parts = [p.file ?? 'config'];
	if (p.line != null) parts.push(`line ${p.line}`);
	if (p.line != null && p.column != null) parts.push(`column ${p.column}`);
	return parts.join(', ');
}

/** Initials for a service without an icon: "Home Assistant" -> "HA", "jellyfin" -> "J". */
export function initials(name: string): string {
	const words = name.trim().split(/[\s\-_.]+/).filter(Boolean);
	if (!words.length) return '?';
	if (words.length === 1) return [...words[0]][0].toUpperCase();
	return ([...words[0]][0] + [...words[1]][0]).toUpperCase();
}

export const plural = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;
