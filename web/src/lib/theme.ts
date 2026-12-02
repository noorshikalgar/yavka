// Themes are sets of CSS variables in app.css, picked by <html data-theme>.
// static/theme.js applies the saved choice before the first paint.

export const THEMES = [
	{ id: 'readable', name: 'Readable' },
	{ id: 'black-metal', name: 'Black Metal' }
] as const;

export type ThemeId = (typeof THEMES)[number]['id'];

export const DEFAULT_THEME: ThemeId = 'readable';
const KEY = 'yavka.theme';

export function isTheme(value: unknown): value is ThemeId {
	return THEMES.some((t) => t.id === value);
}

type Store = Pick<Storage, 'getItem' | 'setItem'>;

function defaultStore(): Store | undefined {
	try {
		return globalThis.localStorage;
	} catch {
		return undefined; // storage blocked (private mode, site data off)
	}
}

export function loadTheme(store: Store | undefined = defaultStore()): ThemeId {
	try {
		const saved = store?.getItem(KEY);
		return isTheme(saved) ? saved : DEFAULT_THEME;
	} catch {
		return DEFAULT_THEME;
	}
}

/** Remembers the choice. Returns false when it could not be stored; the theme still applies for this visit. */
export function saveTheme(id: ThemeId, store: Store | undefined = defaultStore()): boolean {
	try {
		if (!store) return false;
		store.setItem(KEY, id);
		return true;
	} catch {
		return false;
	}
}

export function nextTheme(id: ThemeId): ThemeId {
	const i = THEMES.findIndex((t) => t.id === id);
	return THEMES[(i + 1) % THEMES.length].id;
}

export function themeName(id: ThemeId): string {
	return THEMES.find((t) => t.id === id)?.name ?? id;
}
