// The service worker of the Shield test sites: when a page asks, it requests
// something the filters block and tells the page how that went.
//
// It asks at once (sw), and again when a third of a second (sw2) and a
// second and a half (sw3) have passed. WebView2 shows the browser what a
// worker asks for only from a moment after it has started the worker again
// (one kept from an earlier visit): the first request passes unseen, the
// later ones do not. Four more requests, 25, 50, 100 and 200 ms after the
// first (p25 to p200), say how long that moment is. `age` is for how long
// the worker had been running when the page asked, in milliseconds.
self.addEventListener('install', function () { self.skipWaiting(); });
self.addEventListener('message', function (e) {
  var age = Math.round(performance.now());
  function ask(name) {
    return fetch('/shield-blocked.json?' + name + '=' + Date.now())
      // (blocked is Shield's answer; failed is no answer at all, which is
      // the network's doing or the test server's: shield.html says more.)
      .then(function (r) { return r.ok ? 'loaded' : r.status === 403 ? 'blocked' : 'http' + r.status; }, function () { return 'failed'; })
      .then(function (state) { e.source.postMessage({ shieldSw: name, state: state, age: age }); });
  }
  function later(name, ms) {
    return new Promise(function (done) { setTimeout(done, ms); }).then(function () { return ask(name); });
  }
  e.waitUntil(Promise.all([
    ask('sw'), later('p25', 25), later('p50', 50), later('p100', 100), later('p200', 200),
    later('sw2', 300), later('sw3', 1500)]));
});
