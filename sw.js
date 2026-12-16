// Offline cache for the app shell. Demo books and images are cached on first use.
const CACHE = 'minireader-v1';

const SHELL = [
  './',
  'index.html',
  'manifest.webmanifest',
  'src/styles/tokens.css',
  'src/styles/app.css',
  'src/styles/reader.css',
  'src/core/xml.js',
  'src/core/text.js',
  'src/core/model.js',
  'src/core/bytes.js',
  'src/core/zip.js',
  'src/core/fb2.js',
  'src/core/epub.js',
  'src/core/txt.js',
  'src/core/formats.js',
  'src/core/paging.js',
  'src/store/db.js',
  'src/store/settings.js',
  'src/store/library.js',
  'src/ui/dom.js',
  'src/ui/sheets.js',
  'src/ui/flow.js',
  'src/ui/panels.js',
  'src/ui/reader.js',
  'src/ui/library.js',
  'src/ui/app.js',
  'assets/fonts/ptserif-cyrillic-400-normal.woff2',
  'assets/fonts/ptserif-cyrillic-400-italic.woff2',
  'assets/fonts/ptserif-cyrillic-700-normal.woff2',
  'assets/fonts/ptserif-latin-400-normal.woff2',
  'assets/fonts/ptserif-latin-400-italic.woff2',
  'assets/fonts/ptserif-latin-700-normal.woff2',
  'assets/fonts/ptsans-cyrillic-400-normal.woff2',
  'assets/fonts/ptsans-cyrillic-700-normal.woff2',
  'assets/fonts/ptsans-latin-400-normal.woff2',
  'assets/fonts/ptsans-latin-700-normal.woff2',
  'assets/icons/favicon.svg',
  'assets/icons/icon-192.png',
  'assets/icons/icon-512.png',
  'assets/icons/icon-maskable-512.png',
];

self.addEventListener('install', (event) => {
  event.waitUntil(
    caches.open(CACHE).then((cache) => cache.addAll(SHELL)).then(() => self.skipWaiting()),
  );
});

self.addEventListener('activate', (event) => {
  event.waitUntil(
    caches.keys()
      .then((keys) => Promise.all(keys.filter((k) => k !== CACHE).map((k) => caches.delete(k))))
      .then(() => self.clients.claim()),
  );
});

self.addEventListener('fetch', (event) => {
  const req = event.request;
  if (req.method !== 'GET') return;
  const url = new URL(req.url);
  if (url.origin !== self.location.origin) return;

  event.respondWith(
    caches.match(req, { ignoreSearch: true }).then((hit) => {
      if (hit) return hit;
      return fetch(req).then((res) => {
        if (res && res.ok && (url.pathname.includes('/seed/') || url.pathname.includes('/assets/'))) {
          const copy = res.clone();
          caches.open(CACHE).then((cache) => cache.put(req, copy)).catch(() => {});
        }
        return res;
      }).catch(() => (req.mode === 'navigate' ? caches.match('index.html') : Response.error()));
    }),
  );
});
