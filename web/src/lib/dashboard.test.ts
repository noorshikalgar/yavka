import { describe, expect, it } from 'vitest';
import { filterGroups, initials, plural, serviceCount, where, type Group } from './dashboard';

const svc = (name: string, extra: Partial<Group['services'][number]> = {}) => ({
	id: name.toLowerCase(),
	name,
	url: `http://${name.toLowerCase()}.lan/`,
	host: `${name.toLowerCase()}.lan`,
	icon: null,
	description: null,
	tags: [],
	checked: true,
	...extra
});

const groups: Group[] = [
	{ id: 'infra', name: 'Infrastructure', icon: 'server', services: [svc('Proxmox', { description: 'Hypervisor' }), svc('Pi-hole', { tags: ['dns', 'adblock'] })] },
	{ id: 'media', name: 'Media', icon: null, services: [svc('Jellyfin'), svc('Sonarr', { tags: ['tv'] })] }
];

describe('filterGroups', () => {
	it('returns everything for an empty query', () => {
		expect(filterGroups(groups, '  ')).toBe(groups);
	});
	it('matches name, host, group, description and tags, ignoring case', () => {
		const names = (q: string) => filterGroups(groups, q).flatMap((g) => g.services.map((s) => s.name));
		expect(names('JELLY')).toEqual(['Jellyfin']);
		expect(names('hyper')).toEqual(['Proxmox']);
		expect(names('adblock')).toEqual(['Pi-hole']);
		expect(names('media')).toEqual(['Jellyfin', 'Sonarr']);
		expect(names('sonarr.lan')).toEqual(['Sonarr']);
	});
	it('needs every word to match and drops empty groups', () => {
		const r = filterGroups(groups, 'media tv');
		expect(r).toHaveLength(1);
		expect(r[0].services.map((s) => s.name)).toEqual(['Sonarr']);
		expect(filterGroups(groups, 'nothing here')).toEqual([]);
	});
	it('does not change the original', () => {
		filterGroups(groups, 'jelly');
		expect(serviceCount(groups)).toBe(4);
	});
});

describe('helpers', () => {
	it('where a problem is', () => {
		expect(where({ severity: 'error', message: 'x', file: 'lab/media.yaml', line: 3, column: 5 })).toBe('lab/media.yaml, line 3, column 5');
		expect(where({ severity: 'error', message: 'x', file: null, line: null, column: null })).toBe('config');
	});
	it('initials', () => {
		expect(initials('Home Assistant')).toBe('HA');
		expect(initials('jellyfin')).toBe('J');
		expect(initials('code-server')).toBe('CS');
		expect(initials('  ')).toBe('?');
	});
	it('plural', () => {
		expect(plural(1, 'service')).toBe('1 service');
		expect(plural(3, 'service')).toBe('3 services');
	});
});
