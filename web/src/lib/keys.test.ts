import { describe, expect, it } from 'vitest';
import { nextBox, typing, type Box } from './keys.ts';
import { filterGroups, filterLinks, type Group } from './dashboard.ts';

// A 3-wide grid of 100x80 tiles, 7 tiles: rows of 3, 3 and 1.
const grid: Box[] = Array.from({ length: 7 }, (_, i) => ({ x: (i % 3) * 110, y: Math.floor(i / 3) * 90, w: 100, h: 80 }));

describe('moving between tiles', () => {
	it('goes left and right in reading order, across rows', () => {
		expect(nextBox(grid, 0, 'right')).toBe(1);
		expect(nextBox(grid, 2, 'right')).toBe(3);
		expect(nextBox(grid, 3, 'left')).toBe(2);
		expect(nextBox(grid, 0, 'left')).toBe(-1);
		expect(nextBox(grid, 6, 'right')).toBe(-1);
	});
	it('goes up and down to the nearest tile in the next row', () => {
		expect(nextBox(grid, 1, 'down')).toBe(4);
		expect(nextBox(grid, 5, 'down')).toBe(6);
		expect(nextBox(grid, 6, 'up')).toBe(3);
		expect(nextBox(grid, 1, 'up')).toBe(-1);
		expect(nextBox(grid, 6, 'down')).toBe(-1);
	});
	it('copes with groups: a second grid further down', () => {
		const two = [...grid.slice(0, 2), { x: 0, y: 400, w: 100, h: 80 }];
		expect(nextBox(two, 1, 'down')).toBe(2);
		expect(nextBox(two, 2, 'up')).toBe(0);
		expect(nextBox([], 0, 'down')).toBe(-1);
	});
});

describe('typing', () => {
	it('knows fields from the page', () => {
		expect(typing({ tagName: 'INPUT' } as unknown as EventTarget)).toBe(true);
		expect(typing({ tagName: 'A', isContentEditable: false } as unknown as EventTarget)).toBe(false);
		expect(typing(null)).toBe(false);
	});
});

describe('search', () => {
	const groups: Group[] = [
		{
			id: 'm',
			name: 'Media',
			icon: null,
			services: [
				{ id: 'm/a', name: 'Jellyfin', url: 'http://a/', host: 'a', icon: null, description: null, tags: [], checked: true },
				{ id: 'm/b', name: 'Sonarr', url: 'http://b/', host: 'b', icon: null, description: null, tags: [], checked: true },
				{ id: 'm/c', name: 'Notes', url: 'http://c/', host: 'c', icon: null, description: null, tags: [], checked: false }
			]
		}
	];
	const state = (id: string) => ({ 'm/a': 'down', 'm/b': 'up' })[id];
	it('finds services by their state', () => {
		expect(filterGroups(groups, 'down', state)[0].services.map((s) => s.name)).toEqual(['Jellyfin']);
		expect(filterGroups(groups, 'online', state)[0].services.map((s) => s.name)).toEqual(['Sonarr']);
		expect(filterGroups(groups, 'unchecked', state)[0].services.map((s) => s.name)).toEqual(['Notes']);
		expect(filterGroups(groups, 'media down', state)[0].services).toHaveLength(1);
		expect(filterGroups(groups, 'down')).toEqual([]);
	});
	it('finds bookmarks by name or host', () => {
		const links = [
			{ id: 'b/r', name: 'Router', url: 'http://192.168.1.1/', host: '192.168.1.1', icon: null },
			{ id: 'b/g', name: 'Gitea', url: 'http://git.lan/', host: 'git.lan', icon: null }
		];
		expect(filterLinks(links, 'git').map((l) => l.name)).toEqual(['Gitea']);
		expect(filterLinks(links, '192')).toHaveLength(1);
		expect(filterLinks(links, '')).toHaveLength(2);
	});
});
