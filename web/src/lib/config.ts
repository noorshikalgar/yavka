// The config editor: the server's config API, a line diff for the review
// before saving, and adding a service to the YAML text.
import { getJson, postJson, putJson } from './api.ts';
import type { Problem } from './dashboard.ts';
import { yamlValue } from './docker.ts';

export type ConfigFile = { path: string; exists: boolean; size: number | null; writable: boolean };
export type Overview = {
	dir: string;
	main: string;
	files: ConfigFile[];
	errors: Problem[];
	warnings: Problem[];
	max_bytes: number;
};
export type FileText = { path: string; text: string; hash: string; exists: boolean };
export type Verdict = {
	errors: Problem[];
	warnings: Problem[];
	summary: { services: number; groups: number; bookmarks: number } | null;
};
export type Saved = { saved: boolean; unchanged?: boolean; hash: string; revision?: number; warnings?: Problem[] };
export type BackupInfo = { id: number; at: number; actor: string | null; path: string; size: number };
export type Backup = { id: number; at: number; actor: string | null; path: string; text: string };

const q = (path: string) => encodeURIComponent(path);

export const configApi = {
	overview: () => getJson<Overview>('/api/config'),
	read: (path: string) => getJson<FileText>(`/api/config/file?path=${q(path)}`),
	check: (path: string, text: string) => postJson<Verdict>('/api/config/check', { path, text }, { timeoutMs: 15000 }),
	save: (path: string, text: string, hash: string) =>
		putJson<Saved>('/api/config/file', { path, text, hash }, { timeoutMs: 15000 }),
	backups: (path: string) => getJson<{ backups: BackupInfo[] }>(`/api/config/backups?path=${q(path)}`),
	backup: (id: number) => getJson<Backup>(`/api/config/backups/${id}`)
};

// ---------- diff ----------

export type DiffLine = { kind: 'same' | 'add' | 'del'; text: string; a: number | null; b: number | null };
export type DiffPart = DiffLine | { kind: 'skip'; count: number };

/** Lines compared above this many cells (old x new) are shown as all removed, all added. */
const MAX_CELLS = 4_000_000;

const splitLines = (t: string) => (t === '' ? [] : t.replace(/\r\n/g, '\n').replace(/\n$/, '').split('\n'));

/** A line diff of two texts (longest common subsequence). Line numbers are 1-based. */
export function lineDiff(before: string, after: string): DiffLine[] {
	const a = splitLines(before);
	const b = splitLines(after);
	let start = 0;
	while (start < a.length && start < b.length && a[start] === b[start]) start++;
	let endA = a.length;
	let endB = b.length;
	while (endA > start && endB > start && a[endA - 1] === b[endB - 1]) {
		endA--;
		endB--;
	}
	const out: DiffLine[] = [];
	for (let i = 0; i < start; i++) out.push({ kind: 'same', text: a[i], a: i + 1, b: i + 1 });
	const n = endA - start;
	const m = endB - start;
	if (n * m > MAX_CELLS) {
		for (let i = start; i < endA; i++) out.push({ kind: 'del', text: a[i], a: i + 1, b: null });
		for (let j = start; j < endB; j++) out.push({ kind: 'add', text: b[j], a: null, b: j + 1 });
	} else {
		// len[i][j]: the common subsequence of a[start+i..endA) and b[start+j..endB).
		const w = m + 1;
		const len = new Uint32Array((n + 1) * w);
		for (let i = n - 1; i >= 0; i--)
			for (let j = m - 1; j >= 0; j--)
				len[i * w + j] =
					a[start + i] === b[start + j] ? len[(i + 1) * w + j + 1] + 1 : Math.max(len[(i + 1) * w + j], len[i * w + j + 1]);
		let i = 0;
		let j = 0;
		while (i < n || j < m) {
			if (i < n && j < m && a[start + i] === b[start + j]) {
				out.push({ kind: 'same', text: a[start + i], a: start + i + 1, b: start + j + 1 });
				i++;
				j++;
			} else if (i < n && (j === m || len[(i + 1) * w + j] >= len[i * w + j + 1])) {
				out.push({ kind: 'del', text: a[start + i], a: start + i + 1, b: null });
				i++;
			} else {
				out.push({ kind: 'add', text: b[start + j], a: null, b: start + j + 1 });
				j++;
			}
		}
	}
	const offB = endB - endA;
	for (let i = endA; i < a.length; i++) out.push({ kind: 'same', text: a[i], a: i + 1, b: i + 1 + offB });
	return out;
}

/** The changed lines with `context` lines around them; long unchanged runs become a skip. */
export function hunks(diff: DiffLine[], context = 3): DiffPart[] {
	const keep = diff.map(() => false);
	diff.forEach((d, i) => {
		if (d.kind === 'same') return;
		for (let k = Math.max(0, i - context); k <= Math.min(diff.length - 1, i + context); k++) keep[k] = true;
	});
	const out: DiffPart[] = [];
	let skipped = 0;
	diff.forEach((d, i) => {
		if (keep[i]) {
			if (skipped) out.push({ kind: 'skip', count: skipped });
			skipped = 0;
			out.push(d);
		} else skipped++;
	});
	if (skipped) out.push({ kind: 'skip', count: skipped });
	return out;
}

export function diffCounts(diff: DiffLine[]): { added: number; removed: number } {
	return {
		added: diff.filter((d) => d.kind === 'add').length,
		removed: diff.filter((d) => d.kind === 'del').length
	};
}

// ---------- adding a service ----------

export type NewService = {
	group: string;
	name: string;
	url: string;
	icon?: string;
	description?: string;
	/** A container to check instead of the address. */
	container?: string;
};

/** A URL needs no quotes in YAML unless it has a space or a comment mark. */
const urlValue = (u: string) => (/^[a-z][a-z0-9+.-]*:\/\/[^\s#'"]+$/i.test(u) ? u : JSON.stringify(u));

/** The service as YAML list lines, without indent. */
export function serviceLines(s: NewService): string[] {
	const out = [`- name: ${yamlValue(s.name.trim())}`, `  url: ${urlValue(s.url.trim())}`];
	if (s.icon?.trim()) out.push(`  icon: ${yamlValue(s.icon.trim())}`);
	if (s.description?.trim()) out.push(`  description: ${yamlValue(s.description.trim())}`);
	if (s.container?.trim()) out.push('  check:', '    type: container', `    container: ${yamlValue(s.container.trim())}`);
	return out;
}

const unquote = (v: string) => {
	const t = v.replace(/\s+#.*$/, '').trim();
	if (/^".*"$/.test(t)) {
		try {
			return JSON.parse(t) as string;
		} catch {
			return t.slice(1, -1);
		}
	}
	return /^'.*'$/.test(t) ? t.slice(1, -1).replace(/''/g, "'") : t;
};

const blank = (l: string) => l.trim() === '';
/** A comment at the start of a line: commented-out examples, not part of what is around it. */
const edgeComment = (l: string) => /^#/.test(l);

/** The index after the last line in [from, to) with content; `from` if none. */
function after(lines: string[], from: number, to: number): number {
	let at = from;
	for (let i = from; i < to; i++) if (!blank(lines[i]) && !edgeComment(lines[i])) at = i + 1;
	return at;
}

/**
 * Adds a service to the top-level `groups:` list: into the group of that
 * name when this file has one, else as a new group at the end. Returns the
 * new text and the 1-based line of the new service, or why it could not.
 */
export function addService(text: string, s: NewService): { text: string; line: number } | { error: string } {
	if (!s.name.trim()) return { error: 'The service needs a name.' };
	if (!s.group.trim()) return { error: 'Pick a group for the service.' };
	const eol = text.includes('\r\n') ? '\r\n' : '\n';
	const lines = text.split(/\r?\n/);
	if (lines.length && lines[lines.length - 1] === '') lines.pop();
	const body = serviceLines(s);
	const pad = (n: number, ls: string[]) => ls.map((l) => ' '.repeat(n) + l);
	const finish = (at: number, add: string[], line: number) => {
		lines.splice(at, 0, ...add);
		return { text: lines.join(eol) + eol, line };
	};

	const gi = lines.findIndex((l) => /^groups\s*:/.test(l));
	if (gi < 0) {
		while (lines.length && blank(lines[lines.length - 1])) lines.pop();
		const gap = lines.length ? [''] : [];
		const add = [...gap, 'groups:', `  - name: ${yamlValue(s.group.trim())}`, '    services:', ...pad(6, body)];
		return finish(lines.length, add, lines.length + gap.length + 4);
	}
	const rest = lines[gi].replace(/^groups\s*:/, '').replace(/\s+#.*$|^#.*$/, '').trim();
	if (rest) {
		return { error: 'In this file `groups:` is written on one line (like `groups: []`). Write it as a list first, then add the service.' };
	}
	let end = lines.length;
	for (let i = gi + 1; i < lines.length; i++)
		if (/^[^\s#-]/.test(lines[i])) {
			end = i;
			break;
		}

	// The group items: lines at the list's indent that start with "- ".
	const first = lines.slice(gi + 1, end).find((l) => /^\s*-(\s|$)/.test(l));
	const ind = first ? first.match(/^(\s*)/)![1].length : 2;
	const items: number[] = [];
	for (let i = gi + 1; i < end; i++) if (new RegExp(`^ {${ind}}-(\\s|$)`).test(lines[i])) items.push(i);

	for (let k = 0; k < items.length; k++) {
		const from = items[k];
		const to = k + 1 < items.length ? items[k + 1] : end;
		const keyInd = lines[from].match(/^(\s*-\s+)/)?.[1].length ?? ind + 2;
		let name: string | null = null;
		const own = lines[from].match(/^\s*-\s+name\s*:\s*(.*)$/);
		if (own) name = unquote(own[1]);
		for (let i = from + 1; i < to && name === null; i++) {
			const m = lines[i].match(new RegExp(`^ {${keyInd}}name\\s*:\\s*(.*)$`));
			if (m) name = unquote(m[1]);
		}
		if (name?.toLowerCase() !== s.group.trim().toLowerCase()) continue;

		const si = lines.slice(from, to).findIndex((l, i) => new RegExp(`^ {${keyInd}}services\\s*:`).test(i === 0 ? '' : l));
		if (si < 0) {
			const at = after(lines, from, to);
			return finish(at, [' '.repeat(keyInd) + 'services:', ...pad(keyInd + 2, body)], at + 2);
		}
		const sLine = from + si;
		const flow = lines[sLine].replace(/^\s*services\s*:/, '').replace(/\s+#.*$|^#.*$/, '').trim();
		if (flow) {
			return { error: `The group ${name} writes its services on one line (like \`services: []\`). Write them as a list first.` };
		}
		let sEnd = to;
		for (let i = sLine + 1; i < to; i++) {
			const l = lines[i];
			if (blank(l) || edgeComment(l) || /^\s*#/.test(l)) continue;
			if ((l.match(/^(\s*)/)?.[1].length ?? 0) <= keyInd) {
				sEnd = i;
				break;
			}
		}
		const item = lines.slice(sLine + 1, sEnd).find((l) => /^\s+-(\s|$)/.test(l));
		const sInd = item ? item.match(/^(\s+)/)![1].length : keyInd + 2;
		const at = after(lines, sLine + 1, sEnd);
		return finish(at, pad(sInd, body), at + 1);
	}

	const at = Math.max(after(lines, gi + 1, end), gi + 1);
	const add = [' '.repeat(ind) + `- name: ${yamlValue(s.group.trim())}`, ' '.repeat(ind + 2) + 'services:', ...pad(ind + 4, body)];
	return finish(at, add, at + 3);
}

/** The editor, opened at a problem's file and line. */
export function editorHref(p: Pick<Problem, 'file' | 'line'>): string {
	const q = new URLSearchParams();
	if (p.file) q.set('file', p.file);
	if (p.line) q.set('line', String(p.line));
	const s = q.toString();
	return s ? `/config?${s}` : '/config';
}

/** The text with the given 1-based line selected: for jumping to a problem. */
export function lineRange(text: string, line: number): [number, number] {
	const lines = text.split('\n');
	const n = Math.min(Math.max(line, 1), lines.length);
	let start = 0;
	for (let i = 0; i < n - 1; i++) start += lines[i].length + 1;
	return [start, start + lines[n - 1].length];
}
