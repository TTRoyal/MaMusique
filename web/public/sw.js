// L'app s'ouvre même hors ligne. Une version est gardée en entier et servie en entier : mélanger la
// page d'une version et les styles d'une autre casse l'affichage. La suivante est téléchargée à part,
// et sert dès le chargement suivant. La musique et l'API ne passent jamais par ici.
const VERSION = '__VERSION__'; // empreinte de tous les fichiers, mise par server.mjs
const CACHE = `app-${VERSION}`;
const FILES = ['/', '/app.css', '/playlists.css', '/pc.css', '/party.css', '/bilan.css', '/outage.css', '/app.webmanifest', '/radios/logos.txt', '/manrope.woff2', '/manrope-ext.woff2', '/icons/192.png', '/icons/logo.svg',
  ...['account', 'api', 'aurora', 'auth', 'bilan', 'claude', 'cuts', 'deck', 'decks', 'desk', 'devices', 'dj', 'dj-mix', 'dj-worker', 'find', 'genres', 'homerows', 'homerows-ui', 'icons', 'icons-pc', 'likes', 'log', 'lyrics', 'lyricsview', 'main', 'mix', 'normalize', 'notes', 'onair', 'onair-pages', 'outage', 'outage-ui', 'pages', 'party', 'party-queue', 'party-ui', 'pause', 'playback', 'player', 'playlist-editor', 'playlists', 'profile', 'qr', 'quota', 'quota-ui', 'ready', 'ready-play', 'reco', 'released', 'shared', 'shell', 'sleep', 'sleep-ui', 'store', 'stuck', 'tab-icons', 'ui', 'versions', 'wave'].map((n) => `/js/${n}.js`)];

self.addEventListener('install', (e) => e.waitUntil((async () => {
  const cache = await caches.open(CACHE);
  try {
    await cache.addAll(FILES.map((f) => new Request(f, { cache: 'reload' })));
    // Le site a pu changer de version pendant le téléchargement : on recommencera au prochain lancement.
    if (!(await (await fetch('/sw.js', { cache: 'no-store' })).text()).includes(VERSION)) throw new Error('version changée en route');
  } catch (x) { await caches.delete(CACHE); throw x; }
  // Sans attendre la fermeture de tous les onglets : une page ouverte a déjà lu tous ses fichiers, et
  // recharger doit toujours donner la dernière version (musique en cours ou non).
  self.skipWaiting();
})()));

self.addEventListener('activate', (e) => {
  e.waitUntil((async () => {
    for (const k of await caches.keys()) if (k.startsWith('app-') && k !== CACHE) await caches.delete(k);
    await self.clients.claim();
  })());
});

self.addEventListener('fetch', (e) => {
  const url = new URL(e.request.url);
  // /p/ : la page des invités d'une soirée, qui n'est pas l'app.
  if (e.request.method !== 'GET' || url.origin !== location.origin || url.pathname.startsWith('/p/')) return;
  const key = e.request.mode === 'navigate' ? '/' : url.pathname;
  if (!FILES.includes(key)) return;
  e.respondWith((async () => (await caches.has(CACHE) && await (await caches.open(CACHE)).match(key)) || fetch(e.request))());
});
