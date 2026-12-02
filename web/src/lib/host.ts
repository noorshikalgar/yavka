// The host panel's data, and how its numbers are written.
import { getJson } from './api.ts';

export type HostStats = {
	available: boolean;
	reason: string | null;
	show: boolean;
	name: string;
	sampled_at: number;
	uptime_s: number | null;
	cpu: { pct: number | null; cores: number; load: [number, number, number] | null } | null;
	memory: { total: number; used: number; pct: number } | null;
	temp: { celsius: number; label: string } | null;
	disks: { name: string; path: string; total: number | null; used: number | null; pct: number | null; error: string | null }[];
	network: { iface: string; rx_bps: number | null; tx_bps: number | null; host_view: boolean } | null;
	history: { t: number[]; cpu: (number | null)[]; rx: (number | null)[]; tx: (number | null)[] };
	warn: { cpu: number; memory: number; disk: number; temp: number };
};

export const fetchHost = () => getJson<HostStats>('/api/host');

/** 41_000_000_000 -> "38.2 GB" (powers of 1024, as most tools show them). */
export function bytes(n: number | null | undefined): string {
	if (n == null) return '—';
	const units = ['B', 'KB', 'MB', 'GB', 'TB', 'PB'];
	let v = n;
	let i = 0;
	while (v >= 1024 && i < units.length - 1) {
		v /= 1024;
		i++;
	}
	return `${v >= 100 || i === 0 ? Math.round(v) : v.toFixed(1)} ${units[i]}`;
}

/** "39.0 of 64 GB": both in the bigger number's unit. */
export function ofTotal(used: number, total: number): string {
	const t = bytes(total);
	const unit = t.split(' ')[1];
	const pow = ['B', 'KB', 'MB', 'GB', 'TB', 'PB'].indexOf(unit);
	const u = used / 1024 ** pow;
	// Much smaller than the total: say it in its own unit, not "0.0 of".
	if (u < 0.1) return `${bytes(used)} of ${t}`;
	return `${u >= 100 ? Math.round(u) : u.toFixed(1)} of ${t}`;
}

/** Bytes per second -> megabits per second, as network speeds are given. */
export function mbps(bps: number | null | undefined): string {
	if (bps == null) return '—';
	const m = (bps * 8) / 1e6;
	return m >= 100 ? Math.round(m).toString() : m >= 10 ? m.toFixed(1) : m.toFixed(2);
}

/** "41 days", "1 day 3 h", "3 h 12 min", "12 min". */
export function uptime(s: number | null | undefined): string {
	if (s == null) return '—';
	const d = Math.floor(s / 86400);
	const h = Math.floor((s % 86400) / 3600);
	const m = Math.floor((s % 3600) / 60);
	if (d >= 2) return `${d} days`;
	if (d === 1) return h ? `1 day ${h} h` : '1 day';
	if (h) return m ? `${h} h ${m} min` : `${h} h`;
	return `${m} min`;
}

/** An SVG path for a series in a `w` × `h` box, scaled to `max`; gaps where null. */
export function seriesPath(values: (number | null)[], max: number, w = 300, h = 52): string {
	const n = values.length;
	if (n < 2 || max <= 0) return '';
	const step = w / (n - 1);
	let d = '';
	let pen = false;
	values.forEach((v, i) => {
		if (v == null) {
			pen = false;
			return;
		}
		const y = h - 2 - ((h - 4) * Math.min(v, max)) / max;
		d += `${pen ? 'L' : 'M'}${(i * step).toFixed(1)},${y.toFixed(1)}`;
		pen = true;
	});
	return d;
}
