(function () {
  if (window.top !== window || window.__skanproTrial) return;
  // What was noted and has not left yet. (The way out, a function the
  // script that listens puts into the page, is not there in the first
  // moments of a document.)
  var kept = [];
  Object.defineProperty(window, '__skanproTrial', { value: kept });
  // No kind of note may crowd out the others (a page can fail to load a
  // hundred pictures): so many of a kind from one document, and no more.
  var most = { 'not-loaded': 40, error: 40, rejection: 40, video: 60 };
  var noted = {};
  var send = function () {
    while (kept.length) {
      try { window.skanproTrialNote(kept[0]); } catch (e) { return; }
      kept.shift();
    }
  };
  var tell = function (kind, text) {
    var n = noted[kind] = (noted[kind] || 0) + 1;
    var limit = most[kind] || 150;
    if (n > limit) return;
    kept.push(JSON.stringify({
      t: performance.timeOrigin + performance.now(),
      k: kind,
      s: (n === limit ? '(the last note of this kind that is taken from this document) ' : '') + String(text === undefined ? '' : text).slice(0, 320)
    }));
    send();
  };
  var where = function (u) {
    try { var x = new URL(u, location.href); return x.host + x.pathname.slice(0, 80); } catch (e) { return 'somewhere'; }
  };
  var short = function (s, n) { return String(s || '').replace(/\s+/g, ' ').trim().slice(0, n); };
  var nav = (performance.getEntriesByType && performance.getEntriesByType('navigation')[0]) || {};
  tell('document', location.host + location.pathname + ', arrived by ' + (nav.type || 'unknown') + ', ' + document.readyState);
  var BOX = 'ytd-consent-bump-v2-lightbox';
  var ONE = 'ytd-button-renderer.ytd-consent-bump-v2-lightbox + ytd-button-renderer.ytd-consent-bump-v2-lightbox button[aria-label]';
  var TWO = '.ytd-consent-bump-v2-lightbox > yt-button-shape > button[aria-label="Accept the use of cookies and other data for the purposes described"]';
  window.addEventListener('click', function (e) {
    var path = e.composedPath ? e.composedPath() : [];
    var t = (path.length && path[0].tagName) ? path[0] : e.target;
    var b = (t && t.closest) ? (t.closest('button, a, [role="button"]') || t) : null;
    var inside = !!(t && t.closest && t.closest(BOX));
    tell('click', (e.isTrusted ? 'by a person (trusted)' : 'by a script (not trusted)') + ', ' + (inside ? 'inside' : 'outside') +
      ' the question, on ' + (b ? b.tagName.toLowerCase() + ' "' + short(b.getAttribute('aria-label') || b.textContent, 70) + '"' : 'nothing with a name'));
  }, true);
  window.addEventListener('pagehide', function (e) { tell('leaving', 'pagehide' + (e.persisted ? ', kept for going back' : '')); }, true);
  window.addEventListener('beforeunload', function () { tell('leaving', 'beforeunload'); }, true);
  window.addEventListener('error', function (e) {
    if (e && e.message !== undefined && e.message !== null) {
      tell('error', short(e.message, 160) + ' at ' + where(e.filename) + ':' + e.lineno);
    } else if (e && e.target && e.target.tagName) {
      tell('not-loaded', e.target.tagName.toLowerCase() + ' ' + where(e.target.src || e.target.href || ''));
    }
  }, true);
  window.addEventListener('unhandledrejection', function (e) {
    var r = e.reason;
    tell('rejection', short((r && (r.message || r.name)) || r, 160));
  }, true);
  ['play', 'playing', 'pause', 'ended'].forEach(function (name) {
    document.addEventListener(name, function (e) {
      var v = e.target;
      if (!v || v.tagName !== 'VIDEO') return;
      tell('video', name + ' at ' + (Math.round(v.currentTime * 10) / 10) + ' s' + (v.muted ? ', muted' : ''));
    }, true);
  });
  var seen = function (el) {
    if (!el) return false;
    if (el.checkVisibility && !el.checkVisibility({ visibilityProperty: true, opacityProperty: true })) return false;
    var r = el.getBoundingClientRect();
    return r.width > 1 && r.height > 1;
  };
  var count = function (root, rule) { try { return root.querySelectorAll(rule).length; } catch (e) { return -1; } };
  var lastBox = '', lastTouch = 'x', lastCookie = 'x', ticks = 0;
  var look = function () {
    var box = document.querySelector(BOX);
    var dialog = box && (box.querySelector('tp-yt-paper-dialog') || box);
    var size = box ? (box.textContent || '').length : 0;
    var sig = !box ? 'none' : [seen(dialog), count(box, 'button'), count(document, ONE), count(document, TWO), size].join(' ');
    if (sig !== lastBox) {
      lastBox = sig;
      if (!box) {
        tell('question', 'not in the page');
      } else {
        var words = short(dialog.innerText, 4000);
        tell('question', (seen(dialog) ? 'on the screen' : 'in the page, not on the screen') + '; buttons ' + count(box, 'button') +
          '; the two rules find ' + count(document, ONE) + ' and ' + count(document, TWO) + '; ' + size + ' characters in it; what can be read begins "' +
          words.slice(0, 70) + '" and ends "' + words.slice(-50) + '"');
      }
    }
    var a = navigator.userActivation;
    var touch = a ? String(a.hasBeenActive) : 'unknown';
    if (touch !== lastTouch) { lastTouch = touch; tell('touched', 'the page counts as touched by its user: ' + touch); }
    // (Twice a second is often enough to ask for the cookies.)
    ticks++;
    if (ticks % 5 === 1) {
      var cookie = 'cannot be read';
      try {
        var m = /(?:^|; )SOCS=([^;]{0,3})/.exec(document.cookie || '');
        cookie = m ? 'begins ' + m[1] : 'not there';
      } catch (e) {}
      if (cookie !== lastCookie) { lastCookie = cookie; tell('answer', 'the cookie that holds the answer, as the page can read it: ' + cookie); }
    }
    send();
  };
  look();
  setInterval(look, 100);
  // The moment the question and its first button come into the page: a
  // rule that is to press one of them acts in that same moment.
  var stage = 0;
  var arrival = new MutationObserver(function () {
    var box = document.querySelector(BOX);
    if (!box) return;
    if (stage === 0) { stage = 1; tell('arrival', 'the question came into the page'); }
    if (box.querySelector('button')) {
      tell('arrival', 'its first button came into the page; buttons now ' + count(box, 'button') + '; the two rules find ' + count(document, ONE) + ' and ' + count(document, TWO));
      arrival.disconnect();
    }
  });
  arrival.observe(document, { childList: true, subtree: true });
  // (A question that has not come after a minute is not looked for at
  // every change of the page any more; the look ten times a second goes on.)
  setTimeout(function () { arrival.disconnect(); }, 60000);
})()
