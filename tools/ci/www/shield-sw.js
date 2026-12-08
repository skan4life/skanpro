// The service worker of the Shield test sites: when a page asks, it requests
// something the filters block and tells the page how that went.
self.addEventListener('install', function () { self.skipWaiting(); });
self.addEventListener('message', function (e) {
  fetch('/shield-blocked.json?sw=' + Date.now())
    .then(function (r) { return r.ok ? 'loaded' : 'blocked'; }, function () { return 'blocked'; })
    .then(function (state) { e.source.postMessage({ shieldSw: state }); });
});
