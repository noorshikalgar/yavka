import adapter from '@sveltejs/adapter-static';
import { sveltekit } from '@sveltejs/kit/vite';
import { defineConfig } from 'vitest/config';

// The server (cargo run -p yavka-server) listens on 8470 by default.
const api = process.env.YAVKA_API ?? 'http://127.0.0.1:8470';

export default defineConfig({
	plugins: [
		sveltekit({
			// Single-page app: the Rust server answers unknown paths with index.html.
			adapter: adapter({ fallback: 'index.html' }),
			// Full Content-Security-Policy as a <meta> tag, with hashes for
			// SvelteKit's own start-up script. No inline or remote scripts,
			// no remote fonts, styles or images, and data only goes to Yavka.
			// (frame-ancestors comes from the server's header.)
			csp: {
				mode: 'hash',
				directives: {
					'default-src': ['self'],
					'script-src': ['self'],
					'style-src': ['self', 'unsafe-inline'],
					'img-src': ['self', 'data:'],
					'font-src': ['self'],
					'connect-src': ['self'],
					'manifest-src': ['self'],
					'object-src': ['none'],
					'base-uri': ['self'],
					'form-action': ['self']
				}
			}
		})
	],
	server: {
		port: 5470,
		strictPort: true,
		proxy: { '/api': { target: api, changeOrigin: false } }
	},
	test: {
		include: ['src/**/*.test.ts'],
		environment: 'node'
	}
});
