import { describe, expect, it } from 'vitest';
import { appName, widgetNote, type WidgetState } from './widgets.ts';

const base: WidgetState = { id: 'media/sonarr', kind: 'sonarr', fields: [], read_at: null, error: null, failed_at: null };

describe('widgets', () => {
	it('names the apps', () => {
		expect(appName('pihole')).toBe('Pi-hole');
		expect(appName('other')).toBe('other');
	});
	it('says why numbers failed, and how old the last ones are', () => {
		expect(widgetNote(base, 100)).toBeNull();
		expect(widgetNote({ ...base, error: 'Sonarr refused the key.' }, 100)).toEqual({ reason: 'Sonarr refused the key.', age: null });
		const old = { ...base, error: 'No answer.', fields: [{ label: 'Queued', value: '3', tone: null }], read_at: 1000 };
		expect(widgetNote(old, 1000 + 600)?.age).toMatch(/^These numbers are from 10 min/);
	});
});
