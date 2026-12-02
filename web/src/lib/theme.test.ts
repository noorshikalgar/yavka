import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { DEFAULT_THEME, THEMES, isTheme, loadTheme, nextTheme, saveTheme, themeName, type ThemeId } from './theme';

function memoryStore(initial: Record<string, string> = {}) {
	const data = { ...initial };
	return {
		data,
		getItem: (k: string) => (k in data ? data[k] : null),
		setItem: (k: string, v: string) => {
			data[k] = v;
		}
	};
}

const throwing = {
	getItem: () => {
		throw new Error('blocked');
	},
	setItem: () => {
		throw new Error('blocked');
	}
};

describe('theme', () => {
	it('defaults to readable', () => {
		expect(DEFAULT_THEME).toBe('readable');
		expect(loadTheme(memoryStore())).toBe('readable');
		expect(loadTheme(undefined)).toBe('readable');
	});

	it('remembers a valid choice', () => {
		const s = memoryStore();
		expect(saveTheme('black-metal', s)).toBe(true);
		expect(loadTheme(s)).toBe('black-metal');
	});

	it('ignores junk in storage', () => {
		expect(loadTheme(memoryStore({ 'yavka.theme': '<script>' }))).toBe('readable');
	});

	it('survives blocked storage', () => {
		expect(loadTheme(throwing)).toBe('readable');
		expect(saveTheme('black-metal', throwing)).toBe(false);
		expect(saveTheme('black-metal', undefined)).toBe(false);
	});

	it('cycles through all themes', () => {
		let t: ThemeId = THEMES[0].id;
		const seen = new Set<string>();
		for (let i = 0; i < THEMES.length; i++) {
			seen.add(t);
			t = nextTheme(t);
		}
		expect(seen.size).toBe(THEMES.length);
		expect(t).toBe(THEMES[0].id);
	});

	it('has readable names', () => {
		expect(themeName('black-metal')).toBe('Black Metal');
		expect(isTheme('readable')).toBe(true);
		expect(isTheme('READABLE')).toBe(false);
	});

	it('static/theme.js knows the same themes and storage key', () => {
		const js = readFileSync(new URL('../../static/theme.js', import.meta.url), 'utf8');
		expect(js).toContain("'yavka.theme'");
		for (const t of THEMES) expect(js).toContain(`'${t.id}'`);
	});
});
