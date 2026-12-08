// The service worker of the Shield test sites: when a page asks, it requests
// something the filters block and tells the page how that went.
//
// It asks three times: at once (sw), and again when a third of a second
// (sw2) and a second and a half (sw3) have passed. WebView2 has let the
// first request of a worker that was installed on an earlier visit pass
// unseen; the later ones tell whether that is a matter of time. `age` is
// for how long the worker had been running when the page asked, in
// milliseconds.
self.addEventListener('install', function () { self.skipWaiting(); });
self.addEventListener('message', function (e) {
  var age = Math.round(performance.now());
  function ask(name) {
    return fetch('/shield-blocked.json?' + name + '=' + Date.now())
      .then(function (r) { return r.ok ? 'loaded' : 'blocked'; }, function () { return 'blocked'; })
      .then(function (state) { e.source.postMessage({ shieldSw: name, state: state, age: age }); });
  }
  function later(name, ms) {
    return new Promise(function (done) { setTimeout(done, ms); }).then(function () { return ask(name); });
  }
  e.waitUntil(Promise.all([ask('sw'), later('sw2', 300), later('sw3', 1500)]));
});
