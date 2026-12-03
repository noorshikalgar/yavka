// Yavka docs: colours in code blocks, Copy buttons, tabs, heading links and
// the page list on phones. Everything works without it; this only helps.

const esc = (s) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');

// Splits a line into code and comment: a # at the start or after a space,
// outside quotes, starts a comment (so http://x/#y stays code).
function split(line) {
	let q = null;
	for (let i = 0; i < line.length; i++) {
		const ch = line[i];
		if (q) { if (ch === q) q = null; continue; }
		if (ch === '"' || ch === "'") { q = ch; continue; }
		if (ch === '#' && (i === 0 || /\s/.test(line[i - 1]))) return [line.slice(0, i), line.slice(i)];
	}
	return [line, ''];
}

function yamlLine(line) {
	const [code, comment] = split(line);
	let html = esc(code);
	const m = /^(\s*(?:- )?)([A-Za-z_$][\w.\-]*)(:)(?=\s|$)/.exec(code);
	if (m) html = esc(m[1]) + '<span class="k">' + esc(m[2]) + '</span>' + esc(code.slice(m[1].length + m[2].length));
	html = html.replace(/\$\{[A-Za-z_][A-Za-z0-9_]*(?::-[^}]*)?\}/g, (v) => '<span class="v">' + v + '</span>');
	return html + (comment ? '<span class="c">' + esc(comment) + '</span>' : '');
}

function shLine(line) {
	const [code, comment] = split(line);
	return esc(code) + (comment ? '<span class="c">' + esc(comment) + '</span>' : '');
}

for (const code of document.querySelectorAll('pre > code')) {
	const text = code.textContent.replace(/^\n/, '').replace(/\s+$/, '');
	code.dataset.copy = text;
	const lang = code.className;
	if (lang === 'yaml' || lang === 'sh') {
		const fn = lang === 'yaml' ? yamlLine : shLine;
		code.innerHTML = text.split('\n').map(fn).join('\n');
	} else {
		code.textContent = text;
	}
	const box = code.closest('.code');
	if (!box || box.dataset.nocopy !== undefined) continue;
	const b = document.createElement('button');
	b.type = 'button';
	b.className = 'copy';
	b.textContent = 'Copy';
	b.setAttribute('aria-label', 'Copy ' + (box.querySelector('.file')?.textContent || 'this code'));
	b.addEventListener('click', async () => {
		try {
			await navigator.clipboard.writeText(code.dataset.copy);
			b.textContent = 'Copied';
		} catch {
			b.textContent = 'Select and copy';
		}
		setTimeout(() => (b.textContent = 'Copy'), 2000);
	});
	box.appendChild(b);
}

// Tabs: click or the arrow keys.
for (const list of document.querySelectorAll('[role=tablist]')) {
	const tabs = [...list.querySelectorAll('[role=tab]')];
	const pick = (tab, focus) => {
		for (const t of tabs) {
			const on = t === tab;
			t.setAttribute('aria-selected', on);
			t.tabIndex = on ? 0 : -1;
			document.getElementById(t.getAttribute('aria-controls')).hidden = !on;
		}
		if (focus) tab.focus();
	};
	tabs.forEach((t, i) => {
		t.addEventListener('click', () => pick(t));
		t.addEventListener('keydown', (e) => {
			if (e.key === 'ArrowRight') pick(tabs[(i + 1) % tabs.length], true);
			if (e.key === 'ArrowLeft') pick(tabs[(i - 1 + tabs.length) % tabs.length], true);
		});
	});
}

// A # link after each heading that has an id.
for (const h of document.querySelectorAll('article h2[id], article h3[id]')) {
	const a = document.createElement('a');
	a.className = 'anchor';
	a.href = '#' + h.id;
	a.textContent = '#';
	a.setAttribute('aria-label', 'Link to ' + h.textContent);
	h.appendChild(a);
}

// The page list folds up on phones.
const side = document.querySelector('.side');
const menu = side?.querySelector('.menu');
menu?.addEventListener('click', () => {
	const open = side.classList.toggle('open');
	menu.setAttribute('aria-expanded', open);
});
// Choosing a section closes the list again.
side?.querySelector('nav')?.addEventListener('click', (e) => {
	if (e.target.closest('a') && side.classList.contains('open')) {
		side.classList.remove('open');
		menu.setAttribute('aria-expanded', 'false');
	}
});
