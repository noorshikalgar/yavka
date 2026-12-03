import { describe, expect, it } from 'vitest';
import { ago, chips, countWords, groupEvents, duration, headline, issues, pct, sparkline, summarize, type Status } from './health';
import type { Group } from './dashboard';

const st = (id: string, state: Status['state'], extra: Partial<Status> = {}): Status => ({
	id,
	state,
	since: 100,
	checked_at: 1000,
	latency_ms: 40,
	code: 200,
	error: null,
	failures: 0,
	baseline_ms: 40,
	uptime_24h: 100,
	uptime_7d: 99,
	last_ok_at: 1000,
	target: 'x.lan',
	interval_s: 30,
	history: [],
	...extra
});

describe('words', () => {
	it('counts', () => {
		expect(countWords(1, 'service')).toBe('One service');
		expect(countWords(2, 'service')).toBe('Two services');
		expect(countWords(12, 'service')).toBe('12 services');
	});
	it('ago', () => {
		expect(ago(1000, 1005)).toBe('just now');
		expect(ago(1000, 1045)).toBe('45 s ago');
		expect(ago(1000, 1000 + 4 * 60 + 10)).toBe('4 min ago');
		expect(ago(1000, 1000 + 3 * 3600)).toBe('3 h ago');
		expect(ago(0, 86400 * 1.5)).toBe('yesterday');
		expect(ago(null, 5)).toBe('never');
	});
	it('duration', () => {
		expect(duration(42)).toBe('42 s');
		expect(duration(252)).toBe('4 min 12 s');
		expect(duration(240)).toBe('4 min');
		expect(duration(2 * 3600 + 5 * 60)).toBe('2 h 5 min');
		expect(duration(3 * 86400 + 4 * 3600)).toBe('3 d 4 h');
	});
	it('percent', () => {
		expect(pct(100)).toBe('100%');
		expect(pct(99.996)).toBe('100%');
		expect(pct(99.94)).toBe('99.94%');
		expect(pct(97.91)).toBe('97.9%');
		expect(pct(null)).toBe('—');
	});
});

describe('summary and headline', () => {
	it('counts states, median and last check', () => {
		const s = summarize([st('a', 'up', { latency_ms: 10 }), st('b', 'slow', { latency_ms: 900 }), st('c', 'down', { latency_ms: null, checked_at: 1200 }), st('d', 'pending', { latency_ms: null, checked_at: null, uptime_7d: null })]);
		expect([s.checked, s.up, s.slow, s.down, s.pending]).toEqual([4, 1, 1, 1, 1]);
		expect(s.medianMs).toBe(900);
		expect(s.lastCheck).toBe(1200);
		expect(s.uptime7d).toBe(99);
	});
	it('says what matters', () => {
		const base = summarize([st('a', 'up'), st('b', 'up')]);
		expect(headline(base, 0).text).toBe('All quiet');
		expect(headline(base, 0).lede).toBe('All 2 checked services are answering.');
		const two = summarize([st('a', 'up'), st('b', 'down'), st('c', 'slow')]);
		const h = headline(two, 2);
		expect(h.text + h.accent).toBe('Two services need a look');
		expect(h.lede).toBe('The other one is running normally.');
		expect(headline(summarize([st('a', 'pending')]), 0).text).toBe('Checking your lab');
		const early = headline(summarize([st('a', 'up'), st('b', 'pending'), st('c', 'pending')]), 0);
		expect(early.text + early.accent).toBe('All quiet so far');
		expect(early.lede).toBe('1 of 3 answering; 2 still being checked.');
		expect(headline(summarize([]), 0).text).toBe('Nothing is checked yet');
	});
	it('lists issues, down first', () => {
		const svc = (id: string) => ({ id, name: id, url: '', host: '', icon: null, description: null, tags: [], checked: true });
		const groups: Group[] = [{ id: 'g', name: 'G', icon: null, services: [svc('a'), svc('b'), svc('c')] }];
		const m = new Map([['a', st('a', 'slow')], ['b', st('b', 'up')], ['c', st('c', 'down')]]);
		expect(issues(groups, m).map((i) => i.service.id)).toEqual(['c', 'a']);
	});
});

describe('sparkline', () => {
	it('draws lines with gaps and marks failures', () => {
		const h = [
			{ t: 0, ms: 10, ok: 1, fail: 0 },
			{ t: 1, ms: 20, ok: 1, fail: 0 },
			{ t: 2, ms: null, ok: 0, fail: 0 },
			{ t: 3, ms: 10, ok: 1, fail: 1 }
		];
		const s = sparkline(h, 30, 30);
		expect(s.line.split('M').filter(Boolean)).toHaveLength(2);
		expect(s.area).toContain('Z');
		expect(s.fails).toHaveLength(1);
		expect(sparkline([]).line).toBe('');
		const lone = sparkline([{ t: 0, ms: null, ok: 0, fail: 0 }, { t: 1, ms: 12, ok: 3, fail: 0 }], 200, 30);
		expect(lone.line.split('L')).toHaveLength(2);
		expect(lone.area, 'a lone point has no area under it').toBe('');
	});
});

describe('many problems at once', () => {
	const svc = (id: string, checked = true) => ({ id, name: id.toUpperCase(), url: '', host: '', icon: null, description: null, tags: [], checked });
	const groups: Group[] = [
		{ id: 'media', name: 'Media', icon: null, services: [svc('m1'), svc('m2'), svc('m3'), svc('m4', false)] },
		{ id: 'infra', name: 'Infra', icon: null, services: [svc('i1'), svc('i2'), svc('i3'), svc('i4'), svc('i5'), svc('i6')] }
	];

	it('a group that is all down is one chip', () => {
		const m = new Map([['m1', st('m1', 'down')], ['m2', st('m2', 'down')], ['m3', st('m3', 'down')], ['i1', st('i1', 'slow')], ['i2', st('i2', 'up')]]);
		const c = chips(groups, issues(groups, m));
		expect(c.map((x) => x.kind)).toEqual(['group', 'service']);
		expect(c[0].kind === 'group' && c[0].down).toBe(3);
	});

	it('never shows more than four chips', () => {
		const m = new Map(['i1', 'i2', 'i3', 'i4', 'i5', 'm1'].map((id) => [id, st(id, 'down')] as const));
		const c = chips(groups, issues(groups, m));
		expect(c).toHaveLength(4);
		expect(c[3]).toEqual({ kind: 'more', count: 3 });
	});

	it('names a shared cause when most of the lab is down', () => {
		const s = summarize(['a', 'b', 'c', 'd', 'e'].map((id, i) => st(id, i === 0 ? 'up' : 'down')));
		const h = headline(s, 4);
		expect(h.text + h.accent).toBe('Most of the lab is not answering');
		expect(h.lede).toContain('network, DNS');
		const all = headline(summarize(['a', 'b', 'c'].map((id) => st(id, 'down'))), 3);
		expect(all.text + all.accent).toBe('Nothing is answering');
		const two = headline(summarize([st('a', 'down'), st('b', 'down')]), 2);
		expect(two.text + two.accent, 'two is not a mass outage').toBe('Two services need a look');
	});
});

describe('activity bursts', () => {
	const ev = (id: number, kind: string, name: string, at: number) => ({
		id, at, kind, service_id: name, detail: 'x',
		title: { down: `${name} stopped answering`, up: `${name} is back`, config: 'Config reloaded' }[kind] ?? name
	});
	it('folds a burst into one row and keeps singles', () => {
		const events = [
			ev(9, 'down', 'A', 1000), ev(8, 'down', 'B', 995), ev(7, 'down', 'C', 990), ev(6, 'down', 'D', 985), ev(5, 'down', 'E', 960),
			ev(4, 'config', '', 900),
			ev(3, 'up', 'F', 500), ev(2, 'up', 'G', 100)
		];
		const rows = groupEvents(events);
		expect(rows.map((r) => r.title)).toEqual(['5 services stopped answering', 'Config reloaded', 'F is back', 'G is back']);
		expect(rows[0].detail).toBe('A, B, C and 2 more');
		expect(rows[0].count).toBe(5);
	});
	it('two at once stay separate, and bursts end after two minutes', () => {
		expect(groupEvents([ev(2, 'down', 'A', 100), ev(1, 'down', 'B', 99)])).toHaveLength(2);
		const spread = [ev(3, 'down', 'A', 1000), ev(2, 'down', 'B', 900), ev(1, 'down', 'C', 700)];
		expect(groupEvents(spread)).toHaveLength(3);
	});
});
