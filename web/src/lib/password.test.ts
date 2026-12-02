import { describe, expect, it } from 'vitest';
import { passwordOk, passwordRules } from './password';

describe('password rules', () => {
	it('match the server rules', () => {
		expect(passwordOk('short', 'asha')).toBe(false);
		expect(passwordOk('aaaaaaaaaaaa', 'asha')).toBe(false);
		expect(passwordOk('my-ASHA-password', 'asha')).toBe(false);
		expect(passwordOk('blue tram at dusk', 'asha')).toBe(true);
	});
	it('say which rule fails', () => {
		const r = passwordRules('short', '');
		expect(r.find((x) => x.id === 'length')?.ok).toBe(false);
		expect(r.find((x) => x.id === 'username')?.ok).toBe(true);
	});
	it('count characters, not bytes', () => {
		expect(passwordRules('ååååååååå', '').find((x) => x.id === 'length')?.ok).toBe(false);
	});
});
