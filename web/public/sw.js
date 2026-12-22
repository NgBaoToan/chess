// Service worker: makes the app installable and playable offline.
// Navigations are network-first (to pick up new releases); hashed build assets
// (JS, CSS, WASM) are cache-first because their names change on every build.
const CACHE = 'chess-v5';
const scope = self.registration.scope;
const CORE = ['./', './index.html', './icon.svg', './manifest.webmanifest'].map((p) => new URL(p, scope).href);

self.addEventListener('install', (event) => {
  event.waitUntil(caches.open(CACHE).then((c) => c.addAll(CORE)).then(() => self.skipWaiting()));
});

self.addEventListener('activate', (event) => {
  event.waitUntil(
    caches
      .keys()
      .then((keys) => Promise.all(keys.filter((k) => k !== CACHE).map((k) => caches.delete(k))))
      .then(() => self.clients.claim()),
  );
});

// The first visit loads its assets before this worker is in control, so the page
// sends their URLs and they are cached here for offline play.
self.addEventListener('message', (event) => {
  if (event.data?.type !== 'cache' || !Array.isArray(event.data.urls)) return;
  const urls = event.data.urls.filter((u) => typeof u === 'string' && u.startsWith(scope));
  event.waitUntil(
    caches.open(CACHE).then((c) =>
      Promise.allSettled(urls.map(async (u) => ((await c.match(u, { ignoreVary: true })) ? undefined : c.add(u)))),
    ),
  );
});

self.addEventListener('fetch', (event) => {
  const req = event.request;
  if (req.method !== 'GET' || new URL(req.url).origin !== self.location.origin) return;
  // Account data is private and always changing: never cache it.
  if (req.url.startsWith(new URL('./api/', scope).href)) return;
  if (req.mode === 'navigate') {
    event.respondWith(
      fetch(req)
        .then((res) => {
          const copy = res.clone();
          caches.open(CACHE).then((c) => c.put(new URL('./index.html', scope).href, copy));
          return res;
        })
        .catch(() => caches.match(new URL('./index.html', scope).href, { ignoreVary: true })),
    );
    return;
  }
  event.respondWith(
    // Hosts may send `Vary: Origin`, which would hide cached module scripts.
    caches.match(req, { ignoreVary: true }).then(
      (hit) =>
        hit ||
        fetch(req).then((res) => {
          if (res.ok && res.type === 'basic') {
            const copy = res.clone();
            caches.open(CACHE).then((c) => c.put(req, copy));
          }
          return res;
        }),
    ),
  );
});
