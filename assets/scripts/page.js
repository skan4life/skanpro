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
  // The icons the page names, for the new tab page's tile of its site: the
  // browser picks a big one among them (D-131). Said when the page is
  // parsed and again when it has loaded, for icons added by script.
  var icon = function (e) {
    var icons = [];
    var links = document.querySelectorAll('link[rel][href]');
    for (var i = 0; i < links.length && icons.length < 24; i++) {
      var el = links[i];
      var rel = String(el.getAttribute('rel') || '').toLowerCase();
      if (/(^|\s)(icon|apple-touch-icon|apple-touch-icon-precomposed|fluid-icon)(\s|$)/.test(rel)) {
        icons.push({ href: el.href, rel: rel, sizes: el.getAttribute('sizes') || '', type: el.getAttribute('type') || '' });
      }
    }
    var manifest = document.querySelector('link[rel~="manifest"][href]');
    post({ t: 'icon', icons: icons, manifest: manifest ? manifest.href : '', at: e && e.type === 'load' ? 'load' : 'parsed' });
  };
  addEventListener('DOMContentLoaded', icon);
  addEventListener('load', icon);
  // Back in sight (a tab brought to the front): said once a frame has been
  // drawn, so the browser knows how long coming back took (D-075).
  document.addEventListener('visibilitychange', function () {
    if (document.visibilityState !== 'visible') {
      // Out of sight: a page that may show notifications must keep hearing
      // what comes, so it does not nap (D-086).
      if (window.Notification && Notification.permission === 'granted') post({ t: 'live', why: 'notify' });
      return;
    }
    requestAnimationFrame(function () { setTimeout(function () { post({ t: 'shown' }); }, 0); });
  });
  // A page that keeps a line open to its site (a chat, a call, a live
  // feed) must keep hearing it out of sight, where every other page naps
  // after a few seconds (D-086): said once, when it opens one. The socket
  // is the engine's own, made as the page asked.
  var Socket = window.WebSocket;
  if (typeof Socket === 'function' && typeof Reflect === 'object') {
    var live = false;
    var Live = function WebSocket(url, protocols) {
      var socket = Reflect.construct(Socket, arguments, new.target || Live);
      if (!live) { live = true; post({ t: 'live', why: 'socket' }); }
      return socket;
    };
    Object.setPrototypeOf(Live, Socket);
    Live.prototype = Socket.prototype;
    Object.defineProperty(Live, 'length', { value: Socket.length });
    window.WebSocket = Live;
  }
  // So must a page sending something big to its site (a video, a file for
  // a mail): it sends it in pieces, one after the other, and shows how far
  // it is, which takes XMLHttpRequest. Said once, when a body of 256 KB or
  // more is sent; smaller ones are gone before a nap could come.
  var Xhr = window.XMLHttpRequest;
  if (typeof Xhr === 'function' && Xhr.prototype && typeof Xhr.prototype.send === 'function') {
    var sending = false;
    var sizeOf = function (body) {
      if (!body) return 0;
      if (typeof Blob === 'function' && body instanceof Blob) return body.size;
      if (body instanceof ArrayBuffer || ArrayBuffer.isView(body)) return body.byteLength;
      if (typeof body === 'string') return body.length;
      var size = 0;
      if (typeof FormData === 'function' && body instanceof FormData) {
        body.forEach(function (value) { if (typeof Blob === 'function' && value instanceof Blob) size += value.size; });
      }
      return size;
    };
    var sendIt = Xhr.prototype.send;
    Xhr.prototype.send = function send(body) {
      if (!sending) {
        try { if (sizeOf(body) >= 262144) { sending = true; post({ t: 'live', why: 'upload' }); } } catch (e) {}
      }
      return sendIt.apply(this, arguments);
    };
  }
  // The dock steps aside (D-070): it goes down while the person reads on
  // (scrolls down) or types, or a field near the bottom takes the keyboard,
  // and comes back when they scroll up or bring the pointer to the bottom
  // edge. One word per scroll: a run in one direction says it once, and a
  // pause or a turn starts a new run.
  var run = 0, ran = 0, said = '', tops = new WeakMap();
  var dock = function (a, why) { post({ t: 'dock', a: a, why: why }); };
  addEventListener('scroll', function (e) {
    var el = e.target === document ? document.scrollingElement : e.target;
    // The page itself, or a part of it that scrolls and is most of it (a
    // chat's thread), not a small box that scrolls inside it.
    if (!el || typeof el.scrollTop !== 'number' || (el !== document.scrollingElement && el.clientHeight < innerHeight * 0.4)) return;
    var top = el.scrollTop, was = tops.has(el) ? tops.get(el) : 0;
    tops.set(el, top);
    if (top === was) return;
    var now = Date.now();
    if (now - ran > 1200 || (top > was) !== (run > 0)) { run = 0; said = ''; }
    ran = now;
    run += top - was;
    if (run > 40 && said !== 'hide') { said = 'hide'; dock('hide', 'scroll'); }
    else if (run < -40 && said !== 'show') { said = 'show'; dock('show', 'scroll'); }
  }, { capture: true, passive: true });
  var editable = function (el) {
    while (el && el.shadowRoot && el.shadowRoot.activeElement) el = el.shadowRoot.activeElement;
    if (!el || el.nodeType !== 1) return null;
    if (el.isContentEditable || el.nodeName === 'TEXTAREA') return el;
    if (el.nodeName === 'INPUT' && !/^(button|submit|reset|checkbox|radio|range|color|file|image|hidden)$/i.test(el.type)) return el;
    return null;
  };
  var typed = 0;
  addEventListener('keydown', function (e) {
    // (Not on the browser's own pages: the new tab page's search box is
    // near the top, and the dock has nothing to make room for.)
    if (location.protocol === 'skanpro:') return;
    if (e.ctrlKey || e.altKey || e.metaKey || (e.key.length !== 1 && e.key !== 'Backspace' && e.key !== 'Enter')) return;
    if (Date.now() - typed < 2000 || !editable(document.activeElement)) return;
    typed = Date.now();
    dock('hide', 'type');
  }, true);
  addEventListener('focusin', function () {
    var el = editable(document.activeElement);
    if (!el) return;
    var r = el.getBoundingClientRect();
    if (r.height > 0 && r.bottom > innerHeight - 120) dock('hide', 'field');
  }, true);
  // Keys the page has the first say on (keys.rs, `page_first`): Chrome's
  // Ctrl+K and Ctrl+E go to the address bar unless the page used them (a
  // web app's own search box, say).
  addEventListener('keydown', function (e) {
    if (e.defaultPrevented || !(e.ctrlKey || e.metaKey) || e.altKey || e.shiftKey || e.repeat) return;
    if (e.code === 'KeyK' || e.code === 'KeyE') post({ t: 'pagekey', code: e.code, ctrl: e.ctrlKey, meta: e.metaKey });
  });
  var edge = false;
  addEventListener('mousemove', function (e) {
    var near = e.clientY >= innerHeight - 4;
    if (near && !edge) dock('peek');
    edge = near;
  }, { capture: true, passive: true });
  // A video of the page went into the mini player's window, or left it
  // (D-063): the browser keeps track of whose video is in there, and the
  // window's own buttons and the page's own buttons do not ask it.
  var mini = function (inside) {
    return function (e) { if (e.target && e.target.tagName === 'VIDEO') post({ t: 'mini', on: inside }); };
  };
  addEventListener('enterpictureinpicture', mini(true), true);
  addEventListener('leavepictureinpicture', mini(false), true);
  // The mini player's button on a video (D-071). Over a video that is worth
  // it (not a small or short one), a button at its right edge puts the
  // video into the mini player, or brings it back to the page. The press
  // is the person's own, so the engine opens its window for it. The button
  // lives in a closed shadow root of its own: the page's styles do not
  // reach it and its scripts do not find it.
  // (This part and the next keep their names in functions of their own: a
  // `var` belongs to the whole script, and the dislike count's `button` once
  // overwrote this one's, so the button never came on YouTube.)
  var labels = /*LABELS*/null || { open: 'Mini player', back: 'Back to the page' };
  if (document.pictureInPictureEnabled) (function () {
    var videos = document.getElementsByTagName('video');
    var holder = null, button = null, words = null, target = null, mx = -1, my = -1, queued = false, leaveAt = 0, leaveTimer = 0;
    var worth = function (v, r) {
      if (r.width < 240 || r.height < 135 || v.disablePictureInPicture) return false;
      return document.pictureInPictureElement === v || v.duration >= 30 || v.duration === Infinity;
    };
    var under = function (x, y) {
      for (var i = 0; i < videos.length; i++) {
        var v = videos[i], r = v.getBoundingClientRect();
        if (x >= r.left && x <= r.right && y >= r.top && y <= r.bottom && worth(v, r)) return v;
      }
      return null;
    };
    var build = function () {
      holder = document.createElement('div');
      holder.style.cssText = 'all:initial;position:fixed;left:0;top:0;width:0;height:0;z-index:2147483647;';
      var root = holder.attachShadow({ mode: 'closed' });
      root.innerHTML = '<style>' +
        'button{all:initial;position:fixed;box-sizing:border-box;display:flex;align-items:center;height:36px;padding:0 9px;border-radius:18px;' +
        'border:1px solid rgba(255,255,255,.22);background:rgba(16,16,20,.56);-webkit-backdrop-filter:blur(14px) saturate(1.5);backdrop-filter:blur(14px) saturate(1.5);' +
        'color:#fff;font:600 12.5px/1 "Segoe UI Variable Text","Segoe UI",system-ui,-apple-system,sans-serif;cursor:pointer;user-select:none;' +
        'box-shadow:0 6px 20px rgba(0,0,0,.3),inset 0 1px 0 rgba(255,255,255,.16);opacity:0;transform:translateX(10px) scale(.9);pointer-events:none;' +
        'transition:opacity .16s ease,transform .38s cubic-bezier(.34,1.56,.64,1),background-color .15s ease}' +
        'button.on{opacity:1;transform:none;pointer-events:auto}' +
        'button:hover{background:rgba(16,16,20,.74)}' +
        'button.on:active{transform:scale(.92);transition-duration:.07s}' +
        'button:focus-visible{outline:2px solid #5aa2ff;outline-offset:2px}' +
        'svg{width:18px;height:18px;flex:none;display:block}' +
        'span{max-width:0;overflow:hidden;white-space:nowrap;margin-left:0;transition:max-width .36s cubic-bezier(.34,1.56,.64,1),margin-left .36s cubic-bezier(.34,1.56,.64,1)}' +
        'button:hover span,button:focus-visible span{max-width:180px;margin-left:8px}' +
        '</style><button type="button"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linejoin="round">' +
        '<rect x="3" y="5" width="18" height="14" rx="2.6"/><rect x="11.5" y="11" width="7.5" height="6" rx="1.3" fill="currentColor" stroke="none"/></svg><span></span></button>';
      button = root.querySelector('button');
      words = root.querySelector('span');
      var stop = function (e) { e.stopPropagation(); };
      ['pointerdown', 'mousedown', 'mouseup', 'dblclick'].forEach(function (name) { button.addEventListener(name, stop); });
      button.addEventListener('click', function (e) {
        e.preventDefault();
        e.stopPropagation();
        var v = target;
        if (!v) return;
        var done = function () { place(); };
        if (document.pictureInPictureElement === v) document.exitPictureInPicture().then(done, done);
        else v.requestPictureInPicture().then(done, done);
      });
    };
    var place = function () {
      queued = false;
      var v = under(mx, my);
      var onButton = button && button.classList.contains('on') && (function () {
        var b = button.getBoundingClientRect();
        return mx >= b.left && mx <= b.right && my >= b.top && my <= b.bottom;
      })();
      if (v) { target = v; leaveAt = 0; } else if (!onButton && target) {
        // Off the video: the button waits a moment before it goes.
        if (!leaveAt) leaveAt = Date.now() + 900;
        if (Date.now() >= leaveAt) { target = null; leaveAt = 0; }
        else if (!leaveTimer) leaveTimer = setTimeout(function () { leaveTimer = 0; soon(); }, leaveAt - Date.now() + 20);
      }
      if (!target || document.fullscreenElement || !target.isConnected) {
        if (button) button.classList.remove('on');
        return;
      }
      if (!holder) build();
      if (!holder.isConnected) document.documentElement.appendChild(holder);
      var r = target.getBoundingClientRect();
      words.textContent = document.pictureInPictureElement === target ? labels.back : labels.open;
      button.setAttribute('aria-label', words.textContent);
      button.style.right = Math.max(8, innerWidth - r.right + 14) + 'px';
      button.style.top = Math.round(r.top + r.height / 2 - 18) + 'px';
      button.classList.add('on');
    };
    var soon = function () { if (!queued) { queued = true; requestAnimationFrame(place); } };
    addEventListener('mousemove', function (e) { mx = e.clientX; my = e.clientY; soon(); }, { capture: true, passive: true });
    addEventListener('scroll', function () { if (target) soon(); }, { capture: true, passive: true });
    addEventListener('enterpictureinpicture', function () { if (target) soon(); }, true);
    addEventListener('leavepictureinpicture', function () { if (target) soon(); }, true);
  })();
  // YouTube's dislike count, which YouTube itself no longer shows. The
  // browser asks the Return YouTube Dislike service for the video's number
  // (if the person has not turned that off) and hands it back through
  // __skanproDislikes; this part only names the video and writes the number
  // beside the dislike button.
  if (/(^|\.)youtube\.com$/.test(location.hostname)) (function () {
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
  })();
  // Video that the graphics card plays (D-084). YouTube sends AV1 wherever
  // the engine can play it, also where only the processor can decode it:
  // the video then costs a processor's work and memory, and drops frames at
  // 1080p60 or 4K. Unless the engine says it decodes AV1 in hardware,
  // YouTube is told that AV1 is not there and picks VP9 at the same size
  // and frame rate (graphics cards decode VP9 since 2016). Until the engine
  // answers, a few milliseconds, AV1 counts as not decoded in hardware.
  if (/(^|\.)(youtube\.com|youtube-nocookie\.com|youtubekids\.com)$/.test(location.hostname)) (function () {
    var hide = true;
    var av1 = function (type) { return typeof type === 'string' && /\bav0?1\b/i.test(type); };
    var caps = navigator.mediaCapabilities;
    var info = caps && caps.decodingInfo;
    if (typeof info === 'function') {
      info.call(caps, { type: 'media-source', video: { contentType: 'video/mp4; codecs="av01.0.08M.08"', width: 1920, height: 1080, bitrate: 2500000, framerate: 30 } })
        .then(function (r) { hide = !(r && r.supported && r.powerEfficient); }, function () {});
      caps.decodingInfo = function (config) {
        if (hide && config && config.video && av1(config.video.contentType)) {
          return Promise.resolve({ supported: false, smooth: false, powerEfficient: false, configuration: config });
        }
        return info.apply(this, arguments);
      };
    }
    var wrap = function (owner, name, no) {
      var original = owner && owner[name];
      if (typeof original !== 'function') return;
      owner[name] = function (type) { return hide && av1(type) ? no : original.apply(this, arguments); };
    };
    wrap(window.MediaSource, 'isTypeSupported', false);
    wrap(window.ManagedMediaSource, 'isTypeSupported', false);
    wrap(window.HTMLMediaElement && HTMLMediaElement.prototype, 'canPlayType', '');
  })();
})();
