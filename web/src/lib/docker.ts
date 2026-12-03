// Docker discovery: what the server found, and the snippets that turn a
// container into a tile (labels for compose, or a block for config.yml).
import { getJson } from './api.ts';
import type { Service } from './dashboard.ts';

export type Port = { public: number; private: number };
export type Suggestion = {
	name: string;
	image: string;
	state: string;
	ports: Port[];
	/** The port a tile would link to. */
	port: number | null;
	scheme: 'http' | 'https';
	icon: string | null;
};
export type DockerInfo = {
	enabled: boolean;
	connected: boolean;
	endpoint?: string | null;
	error?: string | null;
	read_at?: number | null;
	containers?: number;
	labelled?: number;
	host?: string | null;
	group?: string;
	suggest?: boolean;
	suggestions?: Suggestion[];
};

export const fetchDocker = () => getJson<DockerInfo>('/api/docker');

/** "sonarr" -> "Sonarr", "home-assistant" -> "Home Assistant". */
export function prettyName(container: string): string {
	return container
		.split(/[-_.]+/)
		.filter(Boolean)
		.map((w) => w[0].toUpperCase() + w.slice(1))
		.join(' ');
}

/** YAML needs quotes around values that would read as something else. */
export function yamlValue(v: string): string {
	return /^[\w./-]([\w ./-]*[\w./-])?$/.test(v) && !/^(true|false|yes|no|on|off|null|~|\d[\d.]*)$/i.test(v) ? v : JSON.stringify(v);
}

/** The labels to add to the container in compose. */
export function labelsFor(s: Suggestion): string {
	const lines = ['labels:', '  yavka.enable: "true"'];
	const pretty = prettyName(s.name);
	if (pretty.toLowerCase() !== s.name.toLowerCase()) lines.push(`  yavka.name: ${yamlValue(pretty)}`);
	if (s.icon) lines.push(`  yavka.icon: ${s.icon}`);
	if (s.ports.length > 1 && s.port) lines.push(`  yavka.port: "${s.port}"`);
	return lines.join('\n');
}

/** A service block for config.yml; the link uses docker.host or this page's host. */
export function yamlFor(s: Suggestion, host: string): string {
	const url = s.port ? `${s.scheme}://${host}:${s.port}` : `http://${host}`;
	const lines = [`- name: ${yamlValue(prettyName(s.name) || s.name)}`, `  url: ${url}`];
	if (s.icon) lines.push(`  icon: ${s.icon}`);
	lines.push('  check:', '    type: container', `    container: ${s.name}`);
	return lines.join('\n');
}

/** The config editor, with "Add a service" filled in for this container. */
export function addHref(s: Suggestion, host: string, group = 'Containers'): string {
	const p = new URLSearchParams({ add: '1', name: prettyName(s.name) || s.name, group, container: s.name });
	p.set('url', s.port ? `${s.scheme}://${host}:${s.port}` : `http://${host}`);
	if (s.icon) p.set('icon', s.icon);
	return `/config?${p}`;
}

/** Where a tile links to: its address, or the published port on the host this page came from. */
export function linkFor(s: Pick<Service, 'url' | 'port'>, loc: { hostname: string }): string | null {
	if (s.url) return s.url;
	if (!s.port) return null;
	const scheme = s.port === 443 || s.port === 8443 ? 'https' : 'http';
	const host = loc.hostname.includes(':') ? `[${loc.hostname}]` : loc.hostname;
	return `${scheme}://${host}:${s.port}/`;
}

/** The host line on a tile. */
export function hostFor(s: Pick<Service, 'url' | 'port' | 'host'>, loc: { hostname: string }): string {
	if (s.url || !s.port) return s.host;
	return `${loc.hostname}:${s.port}`;
}

/** "running" -> "Running", for the state badge. */
export const stateWord = (state: string) => (state ? state[0].toUpperCase() + state.slice(1) : 'Unknown');
