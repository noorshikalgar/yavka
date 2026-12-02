import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import * as lucide from '@lucide/svelte';
import { ICONS } from './icons';

const list = readFileSync(new URL('../../../crates/yavka-server/icons.txt', import.meta.url), 'utf8')
	.split('\n')
	.map((l) => l.trim())
	.filter((l) => l && !l.startsWith('#'));

describe('icons', () => {
	it('match the server list exactly', () => {
		expect(Object.keys(ICONS).sort()).toEqual([...list].sort());
	});
	it('all exist in Lucide', () => {
		for (const [name, comp] of Object.entries(ICONS)) expect(comp, name).toBeTruthy();
		expect(Object.values(ICONS).every((c) => Object.values(lucide).includes(c as never))).toBe(true);
	});
});
