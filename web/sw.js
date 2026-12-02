// Service worker di NPT easy: l'applicazione funziona anche senza connessione.
// VERSIONE viene sostituita dallo script di build a ogni nuova versione.
const CACHE = 'npt-easy-VERSIONE';
const FILES = ['./', 'index.html', 'npt_app.js', 'npt_app_bg.wasm', 'manifest.webmanifest',
               'icona-192.png', 'icona-512.png', 'icona-maskable-512.png', 'apple-touch-icon.png'];

self.addEventListener('install', (e) => {
  e.waitUntil(caches.open(CACHE).then((c) => c.addAll(FILES)).then(() => self.skipWaiting()));
});

self.addEventListener('activate', (e) => {
  e.waitUntil(
    caches.keys()
      .then((keys) => Promise.all(keys.filter((k) => k !== CACHE).map((k) => caches.delete(k))))
      .then(() => self.clients.claim())
  );
});

// Prima la rete (così gli aggiornamenti arrivano subito), poi la cache se si è offline.
self.addEventListener('fetch', (e) => {
  if (e.request.method !== 'GET') return;
  // cache: 'no-cache' evita che il browser usi un npt_app.js nuovo con un .wasm vecchio dopo un aggiornamento.
  e.respondWith(
    fetch(e.request, { cache: 'no-cache' })
      .then((r) => {
        if (r.ok && r.status === 200 && r.type === 'basic') {
          const copia = r.clone();
          caches.open(CACHE).then((c) => c.put(e.request, copia)).catch(() => {});
        }
        return r;
      })
      .catch(() => caches.match(e.request, { ignoreSearch: true }))
  );
});
