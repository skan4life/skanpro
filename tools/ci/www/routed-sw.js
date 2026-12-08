// The service worker of routed/index.html, which says what it is for. Pages
// come from its cache by a rule the engine applies by itself; everything
// else a page asks for passes through the worker.
self.addEventListener('install', function (event) {
  var routed = event.addRoutes
    ? event.addRoutes({ condition: { urlPattern: '/routed/*', requestDestination: 'document', requestMethod: 'GET' }, source: 'cache' })
    : Promise.resolve();
  var cached = caches.open('routed').then(function (cache) { return cache.add('/routed/index.html'); });
  event.waitUntil(Promise.all([routed, cached]).then(function () { return self.skipWaiting(); }));
});
self.addEventListener('activate', function (event) { event.waitUntil(self.clients.claim()); });
self.addEventListener('fetch', function (event) { event.respondWith(fetch(event.request)); });
