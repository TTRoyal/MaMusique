// L'app s'ouvre même hors ligne : ses fichiers sont gardés, et remplacés dès que le serveur en a
// de nouveaux. La musique et l'API ne passent jamais par ici.
const CACHE = 'app-v1';
const FILES = ['/', '/app.css', '/playlists.css', '/pc.css', '/party.css', '/app.webmanifest', '/radios/logos.txt', '/manrope.woff2', '/manrope-ext.woff2', '/icons/192.png', '/icons/logo.svg',
  ...['api', 'auth', 'deck', 'decks', 'desk', 'devices', 'devices-ui', 'dj', 'dj-mix', 'dj-worker', 'find', 'icons', 'icons-pc', 'likes', 'log', 'lyrics', 'lyricsview', 'main', 'mix', 'normalize', 'onair', 'onair-pages', 'pages', 'party', 'party-queue', 'party-ui', 'playback', 'player', 'playlist-editor', 'playlists', 'qr', 'quota', 'reco', 'shared', 'shell', 'store', 'ui', 'wave'].map((n) => `/js/${n}.js`)];

self.addEventListener('install', (e) => {
  self.skipWaiting();
  e.waitUntil(caches.open(CACHE).then((c) => c.addAll(FILES)));
});

self.addEventListener('activate', (e) => {
  e.waitUntil((async () => {
    for (const k of await caches.keys()) if (k.startsWith('app-') && k !== CACHE) await caches.delete(k);
    await self.clients.claim();
  })());
});

self.addEventListener('fetch', (e) => {
  const url = new URL(e.request.url);
  if (e.request.method !== 'GET' || url.origin !== location.origin) return;
  const page = e.request.mode === 'navigate';
  const key = page ? '/' : url.pathname;
  if (!FILES.includes(key)) return;
  e.respondWith((async () => {
    const cache = await caches.open(CACHE);
    const fresh = fetch(e.request).then(async (res) => {
      if (!res.ok) throw new Error(res.status);
      await cache.put(key, res.clone());
      return res;
    });
    // Réseau lent ou absent : la version gardée, et la nouvelle sera prête au lancement suivant.
    const slow = new Promise((_, no) => setTimeout(no, 2500));
    e.waitUntil(fresh.catch(() => {}));
    try { return await Promise.race([fresh, slow]); } catch { return (await cache.match(key)) || fresh; }
  })());
});
