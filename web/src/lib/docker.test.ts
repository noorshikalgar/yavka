import { describe, expect, it } from 'vitest';
import { addHref, hostFor, labelsFor, linkFor, prettyName, stateWord, yamlFor, type Suggestion } from './docker.ts';
import { filterGroups, type Group } from './dashboard.ts';

const sonarr: Suggestion = {
	name: 'sonarr',
	image: 'linuxserver/sonarr',
	state: 'running',
	ports: [{ public: 8989, private: 8989 }],
	port: 8989,
	scheme: 'http',
	icon: 'tv'
};

describe('snippets', () => {
	it('names containers like people would', () => {
		expect(prettyName('home-assistant')).toBe('Home Assistant');
		expect(prettyName('sonarr')).toBe('Sonarr');
		expect(prettyName('my_app.v2')).toBe('My App V2');
	});

	it('makes compose labels', () => {
		expect(labelsFor(sonarr)).toBe('labels:\n  yavka.enable: "true"\n  yavka.icon: tv');
		const two = { ...sonarr, name: 'qbit-torrent', ports: [{ public: 8080, private: 8080 }, { public: 6881, private: 6881 }], port: 8080, icon: null };
		expect(labelsFor(two)).toBe('labels:\n  yavka.enable: "true"\n  yavka.name: Qbit Torrent\n  yavka.port: "8080"');
	});

	it('makes a config.yml block with a container check', () => {
		expect(yamlFor(sonarr, 'nas.lan')).toBe(
			'- name: Sonarr\n  url: http://nas.lan:8989\n  icon: tv\n  check:\n    type: container\n    container: sonarr'
		);
		const https = { ...sonarr, name: 'true', port: 8443, scheme: 'https' as const, icon: null };
		expect(yamlFor(https, 'nas.lan')).toContain('- name: "True"\n  url: https://nas.lan:8443\n');
		expect(yamlFor({ ...sonarr, port: null, ports: [] }, 'nas.lan')).toContain('url: http://nas.lan\n');
	});

	it('says the state in words', () => {
		expect(stateWord('exited')).toBe('Exited');
		expect(stateWord('')).toBe('Unknown');
	});
});

describe('container links', () => {
	const loc = { hostname: '192.168.1.20' };
	it('uses the address when there is one', () => {
		expect(linkFor({ url: 'https://jf.lan/', port: null }, loc)).toBe('https://jf.lan/');
		expect(hostFor({ url: 'https://jf.lan/', port: null, host: 'jf.lan' }, loc)).toBe('jf.lan');
	});
	it('links to the port on this host otherwise', () => {
		expect(linkFor({ url: '', port: 8096 }, loc)).toBe('http://192.168.1.20:8096/');
		expect(linkFor({ url: '', port: 8443 }, loc)).toBe('https://192.168.1.20:8443/');
		expect(linkFor({ url: '', port: 80 }, { hostname: '::1' })).toBe('http://[::1]:80/');
		expect(hostFor({ url: '', port: 8096, host: ':8096' }, loc)).toBe('192.168.1.20:8096');
	});
	it('has no link without a port', () => {
		expect(linkFor({ url: '', port: null }, loc)).toBeNull();
		expect(hostFor({ url: '', port: null, host: '' }, loc)).toBe('');
	});
	it('finds services by container name', () => {
		const groups: Group[] = [
			{
				id: 'c',
				name: 'Containers',
				icon: null,
				services: [{ id: 'c/a', name: 'Movies', url: '', host: '', icon: null, description: null, tags: [], checked: true, container: 'jellyfin', port: 8096 }]
			}
		];
		expect(filterGroups(groups, 'jelly')).toHaveLength(1);
	});
});

describe('adding a container from the editor', () => {
	it('fills in the form', () => {
		const u = new URL(addHref(sonarr, 'nas.lan', 'Media'), 'http://x');
		expect(u.pathname).toBe('/config');
		expect(Object.fromEntries(u.searchParams)).toEqual({
			add: '1',
			name: 'Sonarr',
			group: 'Media',
			container: 'sonarr',
			url: 'http://nas.lan:8989',
			icon: 'tv'
		});
	});
});
