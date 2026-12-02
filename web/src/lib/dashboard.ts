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

/** Every word must match something: name, host, group, description or a tag. */
export function filterGroups(groups: Group[], query: string): Group[] {
	const words = query.toLowerCase().split(/\s+/).filter(Boolean);
	if (!words.length) return groups;
	return groups
		.map((g) => ({
			...g,
			services: g.services.filter((s) => {
				const hay = [s.name, s.host, g.name, s.description ?? '', s.container ?? '', ...s.tags].join(' ').toLowerCase();
				return words.every((w) => hay.includes(w));
			})
		}))
		.filter((g) => g.services.length > 0);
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
