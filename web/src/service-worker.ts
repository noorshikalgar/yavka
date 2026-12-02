/// <reference types="@sveltejs/kit" />
/// <reference no-default-lib="true"/>
/// <reference lib="esnext" />
/// <reference lib="webworker" />
// Makes Yavka installable and lets the app itself open without a network.
// Only the app's own files are kept; nothing from /api is ever cached, so
// no lab data or session stays on the device.
import { assets, immutable } from '$app/manifest';
import { version } from '$app/env';

const sw = self as unknown as ServiceWorkerGlobalScope;
const CACHE = `yavka-${version}`;
const SHELL = '/';
// Paths are relative to the base path, which is the root here.
const ASSETS = [...immutable, ...assets].map((f) => `/${f.path}`).filter((p) => !p.endsWith('.webmanifest'));

sw.addEventListener('install', (event) => {
	event.waitUntil(
		(async () => {
			const cache = await caches.open(CACHE);
			await cache.addAll([...ASSETS, SHELL]);
			await sw.skipWaiting();
		})()
	);
});

sw.addEventListener('activate', (event) => {
	event.waitUntil(
		(async () => {
			for (const key of await caches.keys()) if (key !== CACHE) await caches.delete(key);
			await sw.clients.claim();
		})()
	);
});

sw.addEventListener('fetch', (event) => {
	const req = event.request;
	const url = new URL(req.url);
	if (req.method !== 'GET' || url.origin !== sw.location.origin || url.pathname.startsWith('/api/')) return;
	// Pages: the network first, so a new version shows at once; the cached
	// app when the server cannot be reached (it then says so itself).
	if (req.mode === 'navigate') {
		event.respondWith(
			(async () => {
				try {
					return await fetch(req);
				} catch {
					const cached = await caches.match(SHELL);
					return cached ?? Response.error();
				}
			})()
		);
		return;
	}
	// The app's files never change under the same name: the cache first.
	if (ASSETS.includes(url.pathname)) {
		event.respondWith(caches.match(url.pathname).then((hit) => hit ?? fetch(req)));
	}
});
