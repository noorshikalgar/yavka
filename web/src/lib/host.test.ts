import { describe, expect, it } from 'vitest';
import { bytes, mbps, ofTotal, seriesPath, uptime } from './host';

describe('host numbers', () => {
	it('bytes', () => {
		expect(bytes(512)).toBe('512 B');
		expect(bytes(1536)).toBe('1.5 KB');
		expect(bytes(64 * 1024 ** 3)).toBe('64.0 GB');
		expect(bytes(1.9 * 1024 ** 4)).toBe('1.9 TB');
		expect(bytes(null)).toBe('—');
	});
	it('used of total, in one unit', () => {
		expect(ofTotal(39 * 1024 ** 3, 64 * 1024 ** 3)).toBe('39.0 of 64.0 GB');
		expect(ofTotal(1.4 * 1024 ** 4, 1.9 * 1024 ** 4)).toBe('1.4 of 1.9 TB');
		expect(ofTotal(300 * 1024 ** 2, 1.9 * 1024 ** 4)).toBe('300 MB of 1.9 TB');
	});
	it('network speed in Mb/s', () => {
		expect(mbps(10_525_000)).toBe('84.2');
		expect(mbps(125_000_000)).toBe('1000');
		expect(mbps(1000)).toBe('0.01');
		expect(mbps(null)).toBe('—');
	});
	it('uptime', () => {
		expect(uptime(41 * 86400 + 3600)).toBe('41 days');
		expect(uptime(86400 + 3 * 3600)).toBe('1 day 3 h');
		expect(uptime(3 * 3600 + 12 * 60)).toBe('3 h 12 min');
		expect(uptime(12 * 60)).toBe('12 min');
	});
	it('series paths with gaps', () => {
		const d = seriesPath([1, 2, null, 4, 5], 5, 40, 10);
		expect(d.match(/M/g)).toHaveLength(2);
		expect(seriesPath([1], 5)).toBe('');
	});
});
