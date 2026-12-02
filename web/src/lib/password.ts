// The same rules the server applies to new passwords, shown live while typing.

export const MIN_LEN = 10;

export type Rule = { id: string; label: string; ok: boolean };

export function passwordRules(password: string, username: string): Rule[] {
	const lower = password.toLowerCase();
	const user = username.trim().toLowerCase();
	return [
		{ id: 'length', label: `At least ${MIN_LEN} characters`, ok: [...password].length >= MIN_LEN },
		{ id: 'username', label: 'Does not contain the username', ok: !user || !lower.includes(user) },
		{ id: 'varied', label: 'Not one character repeated', ok: password.length > 0 && new Set(lower).size > 1 }
	];
}

export const passwordOk = (password: string, username: string) => passwordRules(password, username).every((r) => r.ok);
