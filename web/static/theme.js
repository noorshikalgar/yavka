// Apply the saved theme before the page paints. Kept in sync with src/lib/theme.ts.
(function () {
	try {
		var t = localStorage.getItem('yavka.theme');
		if (t === 'readable' || t === 'black-metal') document.documentElement.dataset.theme = t;
	} catch (e) {
		/* storage blocked: keep the default theme */
	}
})();
