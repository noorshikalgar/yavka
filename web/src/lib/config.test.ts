import { describe, expect, it } from 'vitest';
import { addService, diffCounts, editorHref, hunks, lineDiff, lineRange, serviceLines } from './config.ts';

const jelly = { group: 'Media', name: 'Jellyfin', url: 'http://media.lan:8096' };

describe('line diff', () => {
	it('finds added, removed and kept lines', () => {
		const d = lineDiff('a\nb\nc\n', 'a\nB\nc\nd\n');
		expect(d.map((x) => `${x.kind[0]}${x.text}`)).toEqual(['sa', 'db', 'aB', 'sc', 'ad']);
		expect(diffCounts(d)).toEqual({ added: 2, removed: 1 });
		expect(d.find((x) => x.text === 'd')).toMatchObject({ a: null, b: 4 });
	});
	it('handles empty texts and CRLF', () => {
		expect(lineDiff('', '')).toEqual([]);
		expect(lineDiff('', 'x').map((x) => x.kind)).toEqual(['add']);
		expect(lineDiff('a\r\nb\r\n', 'a\nb\n').every((x) => x.kind === 'same')).toBe(true);
	});
	it('folds long unchanged runs', () => {
		const before = Array.from({ length: 20 }, (_, i) => `l${i}`).join('\n');
		const after = before.replace('l10', 'changed');
		const h = hunks(lineDiff(before, after), 2);
		expect(h[0]).toEqual({ kind: 'skip', count: 8 });
		expect(h.filter((x) => x.kind !== 'skip')).toHaveLength(6);
		expect(h[h.length - 1]).toEqual({ kind: 'skip', count: 7 });
	});
});

describe('adding a service', () => {
	it('writes plain YAML, quoting only what needs it', () => {
		expect(serviceLines({ ...jelly, description: 'Films: and shows', container: 'jellyfin' })).toEqual([
			'- name: Jellyfin',
			'  url: http://media.lan:8096',
			'  description: "Films: and shows"',
			'  check:',
			'    type: container',
			'    container: jellyfin'
		]);
	});
	it('adds to the group of that name', () => {
		const text = 'title: Lab\ngroups:\n  - name: media # films\n    icon: film\n    services:\n      - name: Sonarr\n        url: http://s.lan\n\n  - name: Infra\n    services: []\nbookmarks: []\n';
		const r = addService(text, jelly);
		if ('error' in r) throw new Error(r.error);
		expect(r.text).toBe(
			'title: Lab\ngroups:\n  - name: media # films\n    icon: film\n    services:\n      - name: Sonarr\n        url: http://s.lan\n      - name: Jellyfin\n        url: http://media.lan:8096\n\n  - name: Infra\n    services: []\nbookmarks: []\n'
		);
		expect(r.line).toBe(8);
		expect(r.text.split('\n')[r.line - 1]).toBe('      - name: Jellyfin');
	});
	it('adds a new group when there is none of that name', () => {
		const text = 'groups:\n- name: Infra\n  services:\n  - name: Proxmox\n    url: https://pve.lan:8006\nbookmarks: []\n';
		const r = addService(text, jelly);
		if ('error' in r) throw new Error(r.error);
		expect(r.text).toContain('    url: https://pve.lan:8006\n- name: Media\n  services:\n    - name: Jellyfin\n      url: http://media.lan:8096\nbookmarks');
		expect(r.text.split('\n')[r.line - 1]).toBe('    - name: Jellyfin');
	});
	it('works with the starter config, above the commented examples', () => {
		const text = 'title: My lab\n\ngroups:\n#  - name: Media\n#    services:\n\nbookmarks:\n';
		const r = addService(text, jelly);
		if ('error' in r) throw new Error(r.error);
		expect(r.text).toBe(
			'title: My lab\n\ngroups:\n  - name: Media\n    services:\n      - name: Jellyfin\n        url: http://media.lan:8096\n#  - name: Media\n#    services:\n\nbookmarks:\n'
		);
	});
	it('adds a groups list when the file has none', () => {
		const r = addService('title: Lab', jelly);
		if ('error' in r) throw new Error(r.error);
		expect(r.text).toBe('title: Lab\n\ngroups:\n  - name: Media\n    services:\n      - name: Jellyfin\n        url: http://media.lan:8096\n');
		expect(r.text.split('\n')[r.line - 1]).toBe('      - name: Jellyfin');
		const empty = addService('', jelly);
		expect('text' in empty && empty.text.startsWith('groups:')).toBe(true);
	});
	it('adds services to a group without any, and keeps CRLF', () => {
		const r = addService('groups:\r\n  - name: Media\r\n    icon: film\r\n', jelly);
		if ('error' in r) throw new Error(r.error);
		expect(r.text).toBe('groups:\r\n  - name: Media\r\n    icon: film\r\n    services:\r\n      - name: Jellyfin\r\n        url: http://media.lan:8096\r\n');
	});
	it('stops at keys after the services list', () => {
		const text = 'groups:\n  - name: Media\n    services:\n      - name: A\n        url: http://a\n    icon: film\n';
		const r = addService(text, jelly);
		if ('error' in r) throw new Error(r.error);
		expect(r.text).toBe('groups:\n  - name: Media\n    services:\n      - name: A\n        url: http://a\n      - name: Jellyfin\n        url: http://media.lan:8096\n    icon: film\n');
	});
	it('says why when it cannot', () => {
		expect(addService('groups: []\n', jelly)).toHaveProperty('error');
		expect(addService('groups:\n  - name: Media\n    services: []\n', jelly)).toHaveProperty('error');
		expect(addService('', { ...jelly, name: ' ' })).toHaveProperty('error');
	});
});

describe('jumping to a line', () => {
	it('selects the whole line', () => {
		const t = 'ab\ncde\nf';
		expect(lineRange(t, 2)).toEqual([3, 6]);
		expect(lineRange(t, 99)).toEqual([7, 8]);
	});
});

describe('links into the editor', () => {
	it('opens at a file and line', () => {
		expect(editorHref({ file: 'lab/media.yaml', line: 7 })).toBe('/config?file=lab%2Fmedia.yaml&line=7');
		expect(editorHref({ file: null, line: null })).toBe('/config');
	});
});
