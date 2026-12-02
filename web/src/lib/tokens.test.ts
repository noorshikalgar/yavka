// Enforces the contrast rules of docs/design/spec.md on every theme in app.css.
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { contrast } from './contrast';
import { THEMES } from './theme';

const css = readFileSync(new URL('../app.css', import.meta.url), 'utf8');

/** The hex tokens declared in the block whose selector contains `[data-theme='<id>']`. */
function tokens(id: string): Record<string, string> {
	const block = css.match(new RegExp(`\\[data-theme='${id}'\\]\\s*\\{([^}]*)\\}`));
	if (!block) throw new Error(`no block for theme ${id}`);
	const out: Record<string, string> = {};
	for (const m of block[1].matchAll(/--([\w-]+):\s*(#[0-9a-fA-F]{3,6})\s*;/g)) out[m[1]] = m[2];
	return out;
}

const SURFACES = ['bg', 'tile', 'raise', 'hover'];
const TEXT = ['text', 'text-2', 'muted', 'faint', 'accent', 'ok', 'warn', 'down', 'second'];
const GRAPHICS = ['graph'];

describe.each(THEMES.map((t) => t.id))('theme %s', (id) => {
	const t = tokens(id);

	it('declares every token', () => {
		for (const k of [...SURFACES, ...TEXT, ...GRAPHICS, 'line', 'line-2']) expect(t[k], k).toBeDefined();
	});

	it('every text colour is at least 4.5:1 on every surface', () => {
		for (const fg of TEXT)
			for (const bg of SURFACES) {
				const r = contrast(t[fg], t[bg]);
				expect(r, `${fg} ${t[fg]} on ${bg} ${t[bg]} is ${r.toFixed(2)}:1`).toBeGreaterThanOrEqual(4.5);
			}
	});

	it('graph lines are at least 3:1 on every surface', () => {
		for (const fg of GRAPHICS)
			for (const bg of SURFACES) {
				const r = contrast(t[fg], t[bg]);
				expect(r, `${fg} on ${bg} is ${r.toFixed(2)}:1`).toBeGreaterThanOrEqual(3);
			}
	});

	it('status colours are told apart from each other', () => {
		// Status is always icon + word + colour, but the colours alone should still differ.
		expect(t.ok).not.toBe(t.down);
		expect(t.warn).not.toBe(t.down);
	});
});

describe('contrast maths', () => {
	it('matches known WCAG values', () => {
		expect(contrast('#000000', '#ffffff')).toBeCloseTo(21, 5);
		expect(contrast('#777777', '#ffffff')).toBeCloseTo(4.48, 2);
		expect(contrast('#fff', '#ffffff')).toBe(1);
	});
	it('rejects bad colours', () => {
		expect(() => contrast('red', '#000')).toThrow();
	});
});
