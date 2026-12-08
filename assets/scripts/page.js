// Runs in every top-level page before its own scripts (crates/skanpro/src/web.rs,
// PAGE_SCRIPT). Reports what the engine does not tell the browser natively.
// Everything it sends is treated as untrusted by the receiver.
(function () {
  'use strict';
  if (window.top !== window) return;
  var post = function (o) { try { window.ipc.postMessage(JSON.stringify(o)); } catch (e) {} };
  addEventListener('pointerdown', function () { post({ t: 'focus' }); }, true);
  var last = location.href;
  var moved = function () { if (location.href !== last) { last = location.href; post({ t: 'url', href: last }); } };
  ['pushState', 'replaceState'].forEach(function (name) {
    var original = history[name];
    history[name] = function () { var r = original.apply(this, arguments); moved(); return r; };
  });
  addEventListener('popstate', moved);
  addEventListener('hashchange', moved);
  var icon = function () {
    var el = document.querySelector('link[rel~="icon"]') || document.querySelector('link[rel="apple-touch-icon"]');
    post({ t: 'icon', href: el && el.href ? el.href : location.origin + '/favicon.ico' });
  };
  addEventListener('DOMContentLoaded', icon);
  addEventListener('load', icon);
  // A video of the page went into the mini player's window, or left it
  // (D-063): the browser keeps track of whose video is in there, and the
  // window's own buttons and the page's own buttons do not ask it.
  var mini = function (inside) {
    return function (e) { if (e.target && e.target.tagName === 'VIDEO') post({ t: 'mini', on: inside }); };
  };
  addEventListener('enterpictureinpicture', mini(true), true);
  addEventListener('leavepictureinpicture', mini(false), true);
  // YouTube's dislike count, which YouTube itself no longer shows. The
  // browser asks the Return YouTube Dislike service for the video's number
  // (if the person has not turned that off) and hands it back through
  // __skanproDislikes; this part only names the video and writes the number
  // beside the dislike button.
  if (/(^|\.)youtube\.com$/.test(location.hostname)) {
    var shown = '';
    var video = function () {
      var id = location.pathname === '/watch' ? new URLSearchParams(location.search).get('v') : (location.pathname.match(/^\/shorts\/([\w-]{11})/) || [])[1];
      return id && /^[\w-]{11}$/.test(id) ? id : '';
    };
    var button = function () {
      return document.querySelector('ytd-watch-metadata dislike-button-view-model button, #top-level-buttons-computed dislike-button-view-model button, ytd-reel-video-renderer[is-active] dislike-button-view-model button');
    };
    var box = function (b, make) {
      var el = b.querySelector('[data-skanpro=dislikes]') || b.querySelector('.yt-spec-button-shape-next__button-text-content');
      if (!el && make) {
        el = document.createElement('div');
        el.className = 'yt-spec-button-shape-next__button-text-content';
        b.appendChild(el);
        b.classList.remove('yt-spec-button-shape-next--icon-button');
        b.classList.add('yt-spec-button-shape-next--icon-leading');
      }
      if (el) el.setAttribute('data-skanpro', 'dislikes');
      return el;
    };
    var ask = function () {
      var id = video();
      if (!id || id === shown) return;
      shown = id;
      var b = button(), el = b && box(b, false);
      if (el && el.getAttribute('data-skanpro') === 'dislikes') el.textContent = '';
      post({ t: 'dislikes', id: id });
    };
    addEventListener('yt-navigate-finish', ask);
    addEventListener('DOMContentLoaded', ask);
    var compact = function (n) {
      try { return new Intl.NumberFormat(document.documentElement.lang || undefined, { notation: 'compact', maximumFractionDigits: 1 }).format(n); } catch (e) { return String(n); }
    };
    window.__skanproDislikes = function (id, n) {
      if (id !== video() || typeof n !== 'number' || !(n >= 0)) return;
      var tries = 0;
      (function put() {
        if (id !== video()) return;
        var b = button();
        if (!b) { if (++tries < 60) setTimeout(put, 250); return; }
        box(b, true).textContent = compact(n);
      })();
    };
  }
})();
