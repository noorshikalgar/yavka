// Keyboard help and moving between tiles with the arrow keys.

export type Dir = 'left' | 'right' | 'up' | 'down';
export type Box = { x: number; y: number; w: number; h: number };

export const ARROWS: Record<string, Dir> = { ArrowLeft: 'left', ArrowRight: 'right', ArrowUp: 'up', ArrowDown: 'down' };

/**
 * The box to move to from `from`, in direction `dir`, or -1. Left and right
 * stay in the row (and wrap to the next or previous row); up and down pick the
 * nearest box in the next row above or below, by horizontal distance.
 */
export function nextBox(boxes: Box[], from: number, dir: Dir): number {
	const a = boxes[from];
	if (!a) return -1;
	const cx = (b: Box) => b.x + b.w / 2;
	const cy = (b: Box) => b.y + b.h / 2;
	const sameRow = (b: Box) => Math.abs(cy(b) - cy(a)) < a.h / 2;
	if (dir === 'left' || dir === 'right') {
		// Reading order: rows top to bottom, then left to right.
		const order = boxes
			.map((b, i) => ({ b, i }))
			.sort((p, q) => (Math.abs(cy(p.b) - cy(q.b)) < a.h / 2 ? p.b.x - q.b.x : p.b.y - q.b.y));
		const at = order.findIndex((o) => o.i === from);
		const to = order[at + (dir === 'right' ? 1 : -1)];
		return to ? to.i : -1;
	}
	const down = dir === 'down';
	const candidates = boxes
		.map((b, i) => ({ b, i }))
		.filter(({ b, i }) => i !== from && !sameRow(b) && (down ? cy(b) > cy(a) : cy(b) < cy(a)));
	if (!candidates.length) return -1;
	// The nearest row first, then the box closest in x.
	const rowY = down ? Math.min(...candidates.map((c) => cy(c.b))) : Math.max(...candidates.map((c) => cy(c.b)));
	const row = candidates.filter((c) => Math.abs(cy(c.b) - rowY) < c.b.h / 2);
	row.sort((p, q) => Math.abs(cx(p.b) - cx(a)) - Math.abs(cx(q.b) - cx(a)));
	return row[0].i;
}

export type Shortcut = { keys: string[]; what: string };

export const SHORTCUTS: Shortcut[] = [
	{ keys: ['/'], what: 'Search services and bookmarks' },
	{ keys: ['Enter'], what: 'In search: go to the first match' },
	{ keys: ['Esc'], what: 'Clear the search, or close a dialog' },
	{ keys: ['1', '…', '9'], what: 'Go to the first nine services' },
	{ keys: ['←', '↑', '→', '↓'], what: 'Move between services' },
	{ keys: ['p'], what: 'Show only problems, or everything again' },
	{ keys: ['t'], what: 'Switch the theme' },
	{ keys: ['?'], what: 'Show these shortcuts' }
];

/** Whether a key press is meant for a text field rather than a shortcut. */
export function typing(el: EventTarget | null): boolean {
	const t = el as HTMLElement | null;
	return !!t && (t.tagName === 'INPUT' || t.tagName === 'TEXTAREA' || t.tagName === 'SELECT' || t.isContentEditable);
}
