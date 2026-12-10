// Runs in every top-level page before its own scripts (crates/skanpro/src/web.rs,
// PAGE_SCRIPT). Reports what the engine does not tell the browser natively.
// Everything it sends is treated as untrusted by the receiver.
(function () {
  'use strict';
  if (window.top !== window) return;
  var post = function (o) { try { window.ipc.postMessage(JSON.stringify(o)); } catch (e) {} };
  // The engine's own way to the browser, taken before any script of the
  // page runs (D-173). `window.ipc` calls the engine's function by name at
  // each call, so a page could put its own function there and read what
  // goes through; the one message that changes a setting (the switch on a
  // video) goes this way, with the key the page must never see.
  var sendOwn = (function () {
    try {
      var w = window.chrome && window.chrome.webview;
      if (w && typeof w.postMessage === 'function') return w.postMessage.bind(w);
      var h = window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.ipc;
      if (h && typeof h.postMessage === 'function') return h.postMessage.bind(h);
      var i = window.ipc;
      if (i && typeof i.postMessage === 'function') return i.postMessage.bind(i);
    } catch (e) {}
    return null;
  })();
  addEventListener('pointerdown', function () { post({ t: 'focus' }); }, true);
  var last = location.href;
  var moved = function () { if (location.href !== last) { last = location.href; post({ t: 'url', href: last }); } };
  ['pushState', 'replaceState'].forEach(function (name) {
    var original = history[name];
    history[name] = function () { var r = original.apply(this, arguments); moved(); return r; };
  });
  addEventListener('popstate', moved);
  addEventListener('hashchange', moved);
  // Back whole from the engine's back/forward cache (WebKit keeps pages so;
  // WebView2's cache stays off, D-097): the page asks its site for nothing
  // and nothing here runs again, so the browser puts back what it knew of
  // the page when it was left (D-096). Said again a second later, in case
  // the first word was lost while the page came back; the browser takes
  // one word each time the page comes back.
  var kept = 0;
  addEventListener('pageshow', function (e) {
    if (!e.persisted) return;
    var n = ++kept;
    post({ t: 'kept', n: n });
    setTimeout(function () { if (kept === n) post({ t: 'kept', n: n, again: true }); }, 1000);
  });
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
  // web app's own search box, say); Ctrl+0 puts the page's default size
  // back (D-090) unless the page has a use for it (an editor's own);
  // Ctrl+D pins the page and Ctrl+Shift+B keeps the pins out (D-093)
  // unless the page has a use for them (a web mail's delete).
  // Asked once the press has been through all of the page's listeners:
  // this one is on the window from the start, so the page's own on the
  // window come after it.
  addEventListener('keydown', function (e) {
    if (!(e.ctrlKey || e.metaKey) || e.altKey || e.repeat) return;
    var ours = e.shiftKey ? e.code === 'KeyB' : /^(KeyK|KeyE|KeyD|Digit0|Numpad0)$/.test(e.code);
    if (ours) setTimeout(function () {
      if (!e.defaultPrevented) post({ t: 'pagekey', code: e.code, ctrl: e.ctrlKey, meta: e.metaKey, shift: e.shiftKey });
    }, 0);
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
  var labels = /*LABELS*/null || { open: 'Mini player', back: 'Back to the page', video: 'Download video', video_on: true, youtube: false };
  // Beside it, the video download button (D-120): a press asks the browser
  // to look for the qualities this page's video comes in. Not on a video
  // under DRM (it cannot be downloaded), nor on YouTube while SKANPro does
  // not download from there. The browser can turn it off and on again
  // (the setting) through __skanproVideoButton.
  // And a switch (D-172): whether a video that plays with sound goes into
  // the mini player by itself when the person leaves its tab (the setting
  // `mini_on_tab_switch`, D-063), for every video at once and kept. On
  // YouTube it sits in the player's own row of buttons, before the
  // settings wheel; elsewhere it is a glass button above the mini
  // player's. A press is the person's own: a page does not find the switch
  // (closed shadow roots), and a press it makes up is not trusted.
  (function () {
    var pip = !!document.pictureInPictureEnabled;
    var youtube = /(^|\.)(youtube\.com|youtube-nocookie\.com|youtubekids\.com|youtu\.be)$/.test(location.hostname);
    var videoOn = !!labels.video && labels.video_on !== false && (labels.youtube !== false || !youtube);
    var videos = document.getElementsByTagName('video');
    var holder = null, button = null, words = null, flip = null, flipWords = null, grab = null, target = null, mx = -1, my = -1, queued = false, leaveAt = 0, leaveTimer = 0, told = false;
    // Whether the person wants the mini player's button (a setting, D-100):
    // asked of the browser the first time there is a video for it, told
    // again when it changes. Until the answer, no such button. With it
    // comes whether videos go up by themselves (`auto`), for the switch.
    var allowed = null, asked = false, auto = null;
    var canFlip = pip && !!labels.auto && typeof labels.key === 'string' && !!sendOwn;
    var accent = /^#[0-9a-f]{6}$/i.test(labels.accent || '') ? labels.accent : '#4cc2ff';
    var ask = function () {
      if (allowed === null && !asked) { asked = true; post({ t: 'mini.button' }); }
    };
    var big = function (r) { return r.width >= 240 && r.height >= 135; };
    var worthMini = function (v, r) {
      if (!pip || !big(r) || v.disablePictureInPicture) return false;
      return document.pictureInPictureElement === v || v.duration >= 30 || v.duration === Infinity;
    };
    // A background loop that plays without sound or controls is part of
    // the page's look, not a video to keep.
    var worthVideo = function (v, r) {
      if (!videoOn || !big(r) || v.mediaKeys || !(v.readyState >= 1 || v.currentSrc)) return false;
      if (v.loop && v.muted && !v.controls) return false;
      return v.duration >= 3 || v.duration === Infinity;
    };
    var under = function (x, y) {
      for (var i = 0; i < videos.length; i++) {
        var v = videos[i], r = v.getBoundingClientRect();
        if (x >= r.left && x <= r.right && y >= r.top && y <= r.bottom && (worthMini(v, r) || worthVideo(v, r))) return v;
      }
      return null;
    };
    var glyph = '<rect x="3" y="5" width="18" height="14" rx="2.6"/><rect x="11.5" y="11" width="7.5" height="6" rx="1.3" fill="currentColor" stroke="none"/>';
    var icon = function (body, width) {
      return '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="' + width + '" stroke-linecap="round" stroke-linejoin="round">' + body + '</svg>';
    };
    var pill = function (body) {
      return '<button type="button">' + icon(body, 1.8) + '<span></span></button>';
    };
    // The switch's track and knob, the same as the switches of SKANPro's
    // own pages (pages.css): the knob springs across and stretches under
    // the finger. The knob carries the mini player's picture.
    var knob = '<i><b>' + icon(glyph, 2.6) + '</b></i>';
    var knobStyle =
      'i{position:relative;display:block;flex:none;width:32px;height:18px;border-radius:9px;background:rgba(255,255,255,.28);box-shadow:inset 0 0 0 1px rgba(255,255,255,.16);transition:background-color .2s ease,transform .38s cubic-bezier(.34,1.56,.64,1)}' +
      'b{position:absolute;top:2px;left:2px;display:flex;align-items:center;justify-content:center;width:14px;height:14px;border-radius:7px;background:#fff;color:#3a3a42;box-shadow:0 1px 3px rgba(0,0,0,.4);transition:transform .45s cubic-bezier(.34,1.56,.64,1),width .2s ease,color .2s ease}' +
      'b svg{width:10px;height:10px;display:block;flex:none}' +
      '[aria-checked=true] i{background:' + accent + '}' +
      '[aria-checked=true] b{transform:translateX(14px);color:' + accent + '}' +
      '[role=switch]:active b{width:17px}' +
      '[aria-checked=true]:active b{transform:translateX(11px)}';
    var stop = function (e) { e.stopPropagation(); };
    var keep = function (b) {
      ['pointerdown', 'mousedown', 'mouseup', 'dblclick'].forEach(function (name) { b.addEventListener(name, stop); });
      // Space and Enter press the switch, not the page's player.
      b.addEventListener('keydown', function (e) { if (e.key === ' ' || e.key === 'Enter') e.stopPropagation(); });
    };
    // The person pressed a switch: the setting flips for every video, the
    // browser keeps it and tells every page (and this one again).
    var flipped = null;
    var press = function (e) {
      e.preventDefault();
      e.stopPropagation();
      if (!e.isTrusted || auto === null || !canFlip) return;
      auto = !auto;
      shown();
      sendOwn('{"t":"mini.auto","on":' + auto + ',"k":"' + labels.key + '"}');
      if (flipped) flipped();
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
        'button.on+button.on{transition-delay:.04s}' +
        'button:hover{background:rgba(16,16,20,.74)}' +
        'button.on:active{transform:scale(.92);transition-duration:.07s;transition-delay:0s}' +
        'button:focus-visible{outline:2px solid #5aa2ff;outline-offset:2px}' +
        'svg{width:18px;height:18px;flex:none;display:block}' +
        // (A line taller than the letters: the words are cut at their
        // edges while they slide out, and Vietnamese marks stacked above a
        // letter, as in "chuyển", stand above a line of 1.)
        'span{max-width:0;overflow:hidden;white-space:nowrap;margin-left:0;line-height:20px;transition:max-width .36s cubic-bezier(.34,1.56,.64,1),margin-left .36s cubic-bezier(.34,1.56,.64,1)}' +
        'button:hover span,button:focus-visible span,button.say span{max-width:280px;margin-left:8px}' +
        '[role=switch]{padding:0 9px 0 7px}' +
        knobStyle +
        '@media (prefers-reduced-motion:reduce){button,span,i,b{transition-duration:0s!important;transition-delay:0s!important}button{transform:none}}' +
        '</style>' +
        '<button type="button" role="switch" aria-checked="false">' + knob + '<span></span></button>' +
        pill(glyph) +
        pill('<rect x="3" y="3.5" width="18" height="13" rx="2.6"/><path d="M12 6.8v6.2M9.2 10.4l2.8 2.8 2.8-2.8M7 20.5h10"/>');
      var all = root.querySelectorAll('button');
      flip = all[0];
      flipWords = flip.querySelector('span');
      button = all[1];
      words = button.querySelector('span');
      grab = all[2];
      grab.querySelector('span').textContent = labels.video || '';
      grab.setAttribute('aria-label', labels.video || '');
      [flip, button, grab].forEach(keep);
      button.addEventListener('click', function (e) {
        e.preventDefault();
        e.stopPropagation();
        var v = target;
        if (!v) return;
        var done = function () { place(); };
        if (document.pictureInPictureElement === v) document.exitPictureInPicture().then(done, done);
        else v.requestPictureInPicture().then(done, done);
      });
      flip.addEventListener('click', press);
      grab.addEventListener('click', function (e) {
        e.preventDefault();
        e.stopPropagation();
        post({ t: 'video', a: 'get' });
      });
      shown();
    };
    // On YouTube: the switch in the player's row of buttons, with words
    // of its own above it while the pointer is on it.
    var tube = null, tubeButton = null, tubeTip = null, tubeState = null, tubeTimer = 0;
    var gear = function () { return document.querySelector('#movie_player .ytp-settings-button'); };
    var tubeIn = function () { return !!tube && tube.isConnected; };
    var buildTube = function () {
      tube = document.createElement('span');
      tube.style.cssText = 'all:initial;position:relative;display:inline-flex;align-items:center;justify-content:center;flex:none;width:46px;height:100%;vertical-align:top;';
      var root = tube.attachShadow({ mode: 'closed' });
      root.innerHTML = '<style>' +
        'button{all:initial;box-sizing:border-box;display:flex;align-items:center;justify-content:center;width:100%;height:100%;cursor:pointer;-webkit-tap-highlight-color:transparent}' +
        'button:focus-visible{outline:2px solid rgba(255,255,255,.9);outline-offset:-5px;border-radius:10px}' +
        knobStyle +
        'button:active i{transform:scale(.9)}' +
        '.tip{position:absolute;left:50%;bottom:calc(100% + 10px);box-sizing:border-box;white-space:nowrap;padding:7px 11px;border-radius:10px;' +
        'background:rgba(18,18,22,.86);-webkit-backdrop-filter:blur(12px);backdrop-filter:blur(12px);border:1px solid rgba(255,255,255,.14);' +
        'color:#fff;font:500 12.5px/1.3 "Segoe UI Variable Text","Segoe UI",Roboto,system-ui,-apple-system,sans-serif;box-shadow:0 6px 18px rgba(0,0,0,.35);' +
        'opacity:0;pointer-events:none;transform:translate(-50%,6px) scale(.94);transform-origin:50% 100%;transition:opacity .14s ease,transform .34s cubic-bezier(.34,1.56,.64,1)}' +
        'button:hover+.tip,button:focus-visible+.tip,.tip.on{opacity:1;transform:translate(-50%,0) scale(1)}' +
        '.tip em{font-style:normal;font-weight:700;margin-left:6px;color:' + accent + '}' +
        '.tip em.off{color:rgba(255,255,255,.7)}' +
        '@media (prefers-reduced-motion:reduce){i,b,.tip{transition-duration:0s!important}}' +
        '</style>' +
        '<button type="button" role="switch" aria-checked="false">' + knob + '</button><div class="tip"><span></span><em></em></div>';
      tubeButton = root.querySelector('button');
      tubeTip = root.querySelector('.tip');
      tubeTip.querySelector('span').textContent = labels.auto;
      tubeState = tubeTip.querySelector('em');
      keep(tubeButton);
      tubeButton.addEventListener('click', press);
      shown();
    };
    // After a press the words say what it is now, for a moment.
    flipped = function () {
      if (tubeTip) tubeTip.classList.add('on');
      if (flip) flip.classList.add('say');
      clearTimeout(tubeTimer);
      tubeTimer = setTimeout(function () {
        if (tubeTip) tubeTip.classList.remove('on');
        if (flip) flip.classList.remove('say');
      }, 1600);
    };
    var placeTube = function () {
      if (allowed !== true || auto === null) { if (tubeIn()) tube.remove(); return; }
      if (tubeIn()) return;
      var wheel = gear();
      if (!wheel || !wheel.parentNode) return;
      if (!tube) buildTube();
      // As tall as YouTube's own buttons, and in their flow.
      var look = getComputedStyle(wheel);
      if (look.height && look.height !== 'auto') tube.style.height = look.height;
      tube.style.cssFloat = look.cssFloat;
      wheel.parentNode.insertBefore(tube, wheel);
    };
    var shown = function () {
      var yes = auto === true, state = yes ? labels.auto_on : labels.auto_off;
      if (flip) {
        flip.setAttribute('aria-checked', yes ? 'true' : 'false');
        flip.setAttribute('aria-label', labels.auto);
        flipWords.textContent = labels.auto + ': ' + state;
      }
      if (tubeButton) {
        tubeButton.setAttribute('aria-checked', yes ? 'true' : 'false');
        tubeButton.setAttribute('aria-label', labels.auto);
        tubeState.textContent = state;
        tubeState.className = yes ? '' : 'off';
      }
    };
    window.__skanproMiniButton = function (yes, on) {
      allowed = yes === true;
      if (typeof on === 'boolean') auto = on;
      shown();
      if (youtube && canFlip) placeTube();
      soon();
    };
    var on = function (b) { return b && b.classList.contains('on') && (function () {
      var r = b.getBoundingClientRect();
      return mx >= r.left && mx <= r.right && my >= r.top && my <= r.bottom;
    })(); };
    var place = function () {
      queued = false;
      // YouTube's row of buttons: the switch goes in once the browser has
      // answered, and again if YouTube made the row anew.
      if (youtube && canFlip && !tubeIn()) {
        if (allowed === null) { if (!asked && gear()) ask(); } else placeTube();
      }
      var v = under(mx, my);
      var onButton = on(button) || on(grab) || on(flip);
      if (v) { target = v; leaveAt = 0; } else if (!onButton && target) {
        // Off the video: the buttons wait a moment before they go.
        if (!leaveAt) leaveAt = Date.now() + 900;
        if (Date.now() >= leaveAt) { target = null; leaveAt = 0; }
        else if (!leaveTimer) leaveTimer = setTimeout(function () { leaveTimer = 0; soon(); }, leaveAt - Date.now() + 20);
      }
      if (!target || document.fullscreenElement || !target.isConnected) {
        if (button) { button.classList.remove('on'); grab.classList.remove('on'); flip.classList.remove('on'); }
        return;
      }
      var r = target.getBoundingClientRect();
      var mini = worthMini(target, r) && allowed === true, down = worthVideo(target, r);
      if (worthMini(target, r)) ask();
      // The switch goes with the mini player's button, where YouTube's row
      // does not hold it already.
      var switching = mini && canFlip && auto !== null && !tubeIn();
      if (!mini && !down) {
        if (button) { button.classList.remove('on'); grab.classList.remove('on'); flip.classList.remove('on'); }
        return;
      }
      if (!holder) build();
      if (!holder.isConnected) document.documentElement.appendChild(holder);
      var right = Math.max(8, innerWidth - r.right + 14) + 'px';
      // The mini player's button keeps its place at the middle; the switch
      // goes above it and the download button under it (or there when it
      // is alone).
      var top = Math.round(r.top + r.height / 2 - 18);
      words.textContent = document.pictureInPictureElement === target ? labels.back : labels.open;
      button.setAttribute('aria-label', words.textContent);
      button.style.right = right;
      button.style.top = top + 'px';
      button.classList.toggle('on', mini);
      flip.style.right = right;
      flip.style.top = (top - 44) + 'px';
      flip.classList.toggle('on', switching);
      grab.style.right = right;
      grab.style.top = (mini ? top + 44 : top) + 'px';
      grab.classList.toggle('on', down);
    };
    var soon = function () { if (!queued) { queued = true; requestAnimationFrame(place); } };
    addEventListener('mousemove', function (e) { mx = e.clientX; my = e.clientY; soon(); }, { capture: true, passive: true });
    addEventListener('scroll', function () { if (target) soon(); }, { capture: true, passive: true });
    addEventListener('enterpictureinpicture', function () { if (target) soon(); }, true);
    addEventListener('leavepictureinpicture', function () { if (target) soon(); }, true);
    // The browser hears once that the page plays a video worth a look, so
    // that its own video button can show in the top bar.
    addEventListener('loadedmetadata', function (e) {
      var v = e.target;
      if (youtube && canFlip && v && v.tagName === 'VIDEO') soon();
      if (told || !v || v.tagName !== 'VIDEO' || v.mediaKeys || v.videoWidth < 160) return;
      if (v.loop && v.muted && !v.controls) return;
      if (!(v.duration >= 3 || v.duration === Infinity)) return;
      told = true;
      post({ t: 'video', a: 'seen' });
    }, true);
    window.__skanproVideoButton = function (yes) {
      videoOn = !!yes && !!labels.video && (labels.youtube !== false || !youtube);
      if (target) soon();
    };
  })();
  // YouTube's dislike count, which YouTube itself no longer shows. The
  // browser asks the Return YouTube Dislike service for the video's number
  // (if the person has not turned that off) and hands it back through
  // __skanproDislikes; this part only names the video and writes the number
  // beside the dislike button, and keeps it there.
  // YouTube keeps the pages it has shown in the document, hidden: the watch
  // page of the video before, a short seen on the way, each with a dislike
  // button of its own. The number goes to the one in sight, of this video
  // (D-141: written into the first one found, it went to a hidden short's
  // once a short had been seen, and stopped showing for good).
  if (/(^|\.)youtube\.com$/.test(location.hostname)) (function () {
    var TEXT = '.yt-spec-button-shape-next__button-text-content, .ytSpecButtonShapeNextButtonTextContent';
    var LABEL = '.yt-spec-button-shape-with-label__label, [class*="ButtonShapeWithLabelLabel"]';
    var video = function () {
      var id = location.pathname === '/watch' ? new URLSearchParams(location.search).get('v') : (location.pathname.match(/^\/shorts\/([\w-]{11})/) || [])[1];
      return id && /^[\w-]{11}$/.test(id) ? id : '';
    };
    var inSight = function (el) { return el.isConnected && el.getClientRects().length > 0; };
    var button = function (id) {
      var shorts = location.pathname.indexOf('/shorts/') === 0;
      var found = document.querySelectorAll(shorts
        ? 'ytd-reel-video-renderer[is-active] dislike-button-view-model button, reel-action-bar-view-model dislike-button-view-model button'
        : 'ytd-watch-metadata dislike-button-view-model button, #top-level-buttons-computed dislike-button-view-model button, #segmented-dislike-button button');
      for (var i = 0; i < found.length; i++) {
        var b = found[i];
        if (!inSight(b)) continue;
        var page = b.closest('ytd-watch-flexy, ytd-watch-grid');
        var of = page && page.getAttribute('video-id');
        if (!of || of === id) return b;
      }
      return null;
    };
    // Where the number goes: the button's own words if it has a place for
    // them (a short's dislike has its word under the icon), else a place made
    // like the like button's, with the names YouTube gives it today.
    var box = function (b) {
      var el = b.querySelector('[data-skanpro=dislikes]');
      if (el) return el;
      var view = b.closest('dislike-button-view-model') || b;
      var label = view.querySelector(LABEL);
      if (label) el = label.querySelector('span') || label;
      el = el || b.querySelector(TEXT);
      if (!el) {
        var group = view.parentElement && view.parentElement.closest('segmented-like-dislike-button-view-model, ytd-segmented-like-dislike-button-renderer, #top-level-buttons-computed');
        var like = group && group.querySelector('like-button-view-model ' + TEXT.split(', ').join(', like-button-view-model '));
        el = document.createElement('div');
        el.className = like ? like.className : 'yt-spec-button-shape-next__button-text-content';
        b.appendChild(el);
        [['ytSpecButtonShapeNextIconButton', 'ytSpecButtonShapeNextIconLeading'], ['yt-spec-button-shape-next--icon-button', 'yt-spec-button-shape-next--icon-leading']].some(function (names) {
          if (!b.classList.contains(names[0])) return false;
          b.classList.remove(names[0]);
          b.classList.add(names[1]);
          return true;
        }) || b.classList.add('yt-spec-button-shape-next--icon-leading');
      }
      el.setAttribute('data-skanpro', 'dislikes');
      return el;
    };
    var compact = function (n) {
      try { return new Intl.NumberFormat(document.documentElement.lang || undefined, { notation: 'compact', maximumFractionDigits: 1 }).format(n); } catch (e) { return String(n); }
    };
    // The video asked for, when and how often; the number given for it.
    var asked = '', askedAt = 0, tries = 0, known = null, told = '';
    var ask = function () {
      var id = video();
      if (!id || id === asked) return;
      asked = id; askedAt = Date.now(); tries = 1; known = null;
      // The number of the video before goes, also where YouTube keeps its
      // buttons for the next video: no old count beside a new video.
      document.querySelectorAll('[data-skanpro=dislikes]').forEach(function (el) { el.textContent = ''; });
      post({ t: 'dislikes', id: id });
    };
    var put = function () {
      var id = video();
      if (!known || known.id !== id) return;
      var b = button(id);
      if (!b) return;
      var el = box(b), text = compact(known.n);
      if (el.textContent !== text) el.textContent = text;
      if (told !== id) { told = id; post({ t: 'dislikes.shown', id: id }); }
    };
    addEventListener('yt-navigate-finish', ask);
    addEventListener('DOMContentLoaded', ask);
    window.__skanproDislikes = function (id, n) {
      if (id !== video() || typeof n !== 'number' || !(n >= 0)) return;
      known = { id: id, n: n };
      put();
    };
    // Every second and a half while the page is in sight: the number back
    // where YouTube took it away (it makes its buttons anew now and then), a
    // video that came without the event asked for, and an answer that did
    // not come asked for again, twice at most. A few lookups of a handful of
    // elements: nothing while the page is out of sight or not a video.
    setInterval(function () {
      if (document.visibilityState !== 'visible' || !video()) return;
      if (video() !== asked) { ask(); return; }
      if (known) { put(); return; }
      if (tries < 3 && Date.now() - askedAt > 8000) {
        tries++; askedAt = Date.now();
        post({ t: 'dislikes', id: asked });
      }
    }, 1500);
  })();
  // The colour at the top of the page (D-092): the browser's top bar takes
  // it as its ground, so that the page seems to run up to the window's
  // edge. Read from the styles of what is drawn a few pixels down (below a
  // thin accent line, if the page has one) at a quarter, a half and three
  // quarters of the width; two that agree make the colour. A picture, a
  // gradient or a video there gives none (''), and the bar keeps the
  // theme's. Said only when it changes, and looked at again whenever the
  // page may have changed it: loaded, scrolled, resized, clicked, back in
  // sight, its colour scheme or the classes on its root switched.
  (function () {
    var said = null, timer = 0, DOWN = 6;
    var MEDIA = /^(IMG|VIDEO|CANVAS|IFRAME|EMBED|OBJECT|PICTURE)$/;
    var hex = function (c) {
      var m = /^rgba?\(([\d.]+),\s*([\d.]+),\s*([\d.]+)(?:,\s*([\d.]+))?\)$/.exec(c || '');
      if (!m || (m[4] !== undefined && +m[4] < 0.95)) return null;
      return '#' + [m[1], m[2], m[3]].map(function (v) { return ('0' + Math.min(255, Math.round(+v)).toString(16)).slice(-2); }).join('');
    };
    var up = function (el) { return el.parentElement || (el.parentNode && el.parentNode.host) || null; };
    var at = function (x, y) {
      var el = document.elementFromPoint(x, y);
      while (el && el.shadowRoot) {
        var inner = el.shadowRoot.elementFromPoint(x, y);
        if (!inner || inner === el) break;
        el = inner;
      }
      return el;
    };
    var ground = function (el) {
      for (; el && el.nodeType === 1; el = up(el)) {
        if (MEDIA.test(el.tagName) || (window.SVGElement && el instanceof SVGElement)) return '';
        var style = getComputedStyle(el);
        if (style.backgroundImage !== 'none') return '';
        var c = hex(style.backgroundColor);
        if (c) return c;
      }
      // Nothing solid up to the root: the canvas, white unless the page
      // asks for a dark one.
      var scheme = getComputedStyle(document.documentElement).colorScheme || '';
      var dark = /dark/.test(scheme) && (!/light/.test(scheme) || matchMedia('(prefers-color-scheme: dark)').matches);
      return dark ? '#121212' : '#ffffff';
    };
    var look = function () {
      timer = 0;
      if (document.visibilityState !== 'visible' || !document.body) return;
      var w = document.documentElement.clientWidth || innerWidth, y = Math.min(DOWN, innerHeight - 1);
      if (w < 8 || y < 0) return;
      var a = [1, 2, 3].map(function (i) { var el = at(w * i / 4, y); return el ? ground(el) : ''; });
      var c = a[0] === a[1] || a[0] === a[2] ? a[0] : a[1] === a[2] ? a[1] : '';
      if (c !== said) { said = c; post({ t: 'top', c: c }); }
    };
    // Looked at just after a frame is drawn, when the page's layout is
    // fresh: a look never makes the engine lay the page out early.
    var soon = function (ms) {
      if (!timer) timer = setTimeout(function () { requestAnimationFrame(function () { setTimeout(look, 0); }); }, ms);
    };
    var later = function (ms) { setTimeout(function () { soon(0); }, ms); };
    var roots = new MutationObserver(function () { soon(100); });
    addEventListener('DOMContentLoaded', function () {
      soon(0);
      var watch = { attributes: true, attributeFilter: ['class', 'style', 'data-theme', 'dark'] };
      roots.observe(document.documentElement, watch);
      if (document.body) roots.observe(document.body, watch);
    });
    addEventListener('load', function () { soon(0); later(1000); });
    addEventListener('scroll', function () { soon(200); }, { capture: true, passive: true });
    addEventListener('resize', function () { soon(150); });
    addEventListener('click', function () { later(350); }, true);
    document.addEventListener('visibilitychange', function () { if (document.visibilityState === 'visible') soon(0); });
    // Back from the back-forward cache: the browser has forgotten it.
    addEventListener('pageshow', function (e) { if (e.persisted) { said = null; soon(0); } });
    try { matchMedia('(prefers-color-scheme: dark)').addEventListener('change', function () { soon(50); }); } catch (e) {}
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
