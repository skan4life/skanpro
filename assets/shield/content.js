// Shield's part inside a page. The app registers this script for one site
// at a time, to run before anything of the page's own, in every frame of
// that site. Three things are filled in by the app: the site's host (HOST),
// the settings for the site as JSON text (CONFIG), and the scriptlets the
// filter lists ask for (SCRIPTLETS). All of it is local to this function:
// the page sees none of it.
(function (site, settings, scriptlets) {
  'use strict';

  // The engine runs every registered script in every document; this one is
  // for one site only. An empty frame (about:blank) has no address of its
  // own but belongs to the page that made it. Elsewhere the script ends
  // here, before its settings are even read.
  var host = '';
  try { host = location.hostname || new URL(self.origin).hostname; } catch (e) {}
  if (host !== site) return;
  // Once per document. The app sends this script after a document as well,
  // when it cannot tell whether the document started with it. The mark is
  // a style property registered under our name: a document takes a name
  // once and says so the second time, and unlike a property of `document`
  // it is in no list a page can read.
  try { CSS.registerProperty({ name: '--skanpro-shield', syntax: '*', inherits: false }); } catch (e) {
    if (e && e.name === 'InvalidModificationError') return;
  }
  var cfg = JSON.parse(settings);

  var top = false;
  try { top = self === self.top; } catch (e) {}

  // The app hears the top document only, and treats what it hears as a
  // hint from a stranger.
  var post = function () {};
  try {
    var ipc = window.ipc;
    if (top && ipc && typeof ipc.postMessage === 'function') {
      post = function (message) { try { ipc.postMessage(JSON.stringify(message)); } catch (e) {} };
    }
  } catch (e) {}

  // 1. Scriptlets go first: they change what the page's own scripts are
  // about to find.
  try { scriptlets(); } catch (e) { post({ t: 'shield.error', what: String(e && e.message || e).slice(0, 200) }); }

  // 2. Elements to hide, as a style sheet that lives outside the document
  // tree, where page scripts do not find it and cannot take it out.
  var sheet = null;
  function rule(selector, style) {
    try {
      if (!sheet) {
        sheet = new CSSStyleSheet();
        document.adoptedStyleSheets = document.adoptedStyleSheets.concat(sheet);
      }
      sheet.insertRule(selector + '{' + style + '}', sheet.cssRules.length);
    } catch (e) { /* one selector this engine does not know: skip that one */ }
  }
  var i;
  for (i = 0; i < cfg.hide.length; i++) rule(cfg.hide[i], 'display:none!important');
  for (i = 0; i < cfg.css.length; i++) rule(cfg.css[i][0], cfg.css[i][1]);

  // 3. Filters that plain CSS cannot say: "the box whose text is
  // Sponsored", "three levels above this element". The steps are the ones
  // the filter syntax defines; each takes a set of elements and gives a set.
  function pattern(text) {
    var m = /^\/(.+)\/([gimsuy]*)$/.exec(text);
    if (m) { try { return new RegExp(m[1], m[2]); } catch (e) {} }
    return null;
  }
  function tester(text) {
    var re = pattern(text);
    return re ? function (s) { re.lastIndex = 0; return re.test(s); } : function (s) { return s.indexOf(text) !== -1; };
  }
  function exact(text) {
    var re = pattern(text);
    return re ? function (s) { re.lastIndex = 0; return re.test(s); } : function (s) { return s === text; };
  }
  function unquote(s) {
    s = s.trim();
    var q = s.charAt(0);
    return s.length > 1 && (q === '"' || q === "'") && s.charAt(s.length - 1) === q ? s.slice(1, -1) : s;
  }
  // The elements a selector finds when it goes on from `node`: " > a"
  // (inside it), ".b" (the node itself, if it also is that), " + c" (next
  // to it). Asked of the parent, by the node's position among its children.
  function onward(node, selector) {
    var parent = node.parentElement;
    if (!parent) return [];
    var position = 1;
    for (var s = node.previousElementSibling; s; s = s.previousElementSibling) position++;
    try { return Array.prototype.slice.call(parent.querySelectorAll(':scope > :nth-child(' + position + ')' + selector)); } catch (e) { return []; }
  }
  var steps = {
    'css-selector': function (nodes, arg, first) {
      var out = [];
      nodes.forEach(function (node) {
        var found;
        if (first) { try { found = Array.prototype.slice.call(document.querySelectorAll(arg)); } catch (e) { found = []; } }
        else found = onward(node, arg);
        found.forEach(function (el) { if (out.indexOf(el) === -1) out.push(el); });
      });
      return out;
    },
    'has-text': function (nodes, arg) {
      var test = tester(arg);
      return nodes.filter(function (el) { return test(el.textContent || ''); });
    },
    'min-text-length': function (nodes, arg) {
      var n = parseInt(arg, 10);
      return nodes.filter(function (el) { return (el.textContent || '').length >= n; });
    },
    'matches-attr': function (nodes, arg) {
      var at = arg.indexOf('=');
      var name = exact(unquote(at === -1 ? arg : arg.slice(0, at)));
      var value = at === -1 ? null : exact(unquote(arg.slice(at + 1)));
      return nodes.filter(function (el) {
        var attrs = el.attributes;
        for (var k = 0; k < attrs.length; k++) {
          if (name(attrs[k].name) && (!value || value(attrs[k].value))) return true;
        }
        return false;
      });
    },
    'matches-css': function (nodes, arg, first, pseudo) {
      var at = arg.indexOf(':');
      if (at === -1) return [];
      var name = arg.slice(0, at).trim();
      var value = exact(arg.slice(at + 1).trim());
      return nodes.filter(function (el) {
        try { return value(getComputedStyle(el, pseudo || null).getPropertyValue(name)); } catch (e) { return false; }
      });
    },
    'matches-css-before': function (nodes, arg) { return steps['matches-css'](nodes, arg, false, '::before'); },
    'matches-css-after': function (nodes, arg) { return steps['matches-css'](nodes, arg, false, '::after'); },
    'matches-path': function (nodes, arg) {
      return tester(arg)(location.pathname + location.search) ? nodes : [];
    },
    'upward': function (nodes, arg) {
      var levels = /^\d+$/.test(arg) ? parseInt(arg, 10) : 0;
      var out = [];
      nodes.forEach(function (el) {
        var up = el;
        if (levels) { for (var k = 0; k < levels && up; k++) up = up.parentElement; }
        else { try { up = el.parentElement ? el.parentElement.closest(arg) : null; } catch (e) { up = null; } }
        if (up && out.indexOf(up) === -1) out.push(up);
      });
      return out;
    },
    'xpath': function (nodes, arg) {
      var out = [];
      nodes.forEach(function (node) {
        try {
          var found = document.evaluate(arg, node, null, XPathResult.UNORDERED_NODE_SNAPSHOT_TYPE, null);
          for (var k = 0; k < found.snapshotLength; k++) {
            var el = found.snapshotItem(k);
            if (el.nodeType === 1 && out.indexOf(el) === -1) out.push(el);
          }
        } catch (e) {}
      });
      return out;
    }
  };
  function matches(filter) {
    var nodes = [document.documentElement];
    for (var k = 0; k < filter.selector.length && nodes.length; k++) {
      var step = steps[filter.selector[k].type];
      if (!step) return [];
      nodes = step(nodes, filter.selector[k].arg, k === 0);
    }
    return nodes;
  }
  function act(el, action) {
    if (!action) { el.style.setProperty('display', 'none', 'important'); return; }
    switch (action.type) {
      case 'remove': el.remove(); break;
      case 'style': el.style.cssText += ';' + action.arg; break;
      case 'remove-attr': el.removeAttribute(action.arg); break;
      case 'remove-class': el.classList.remove(action.arg); break;
    }
  }
  var handled = typeof WeakSet === 'function' ? new WeakSet() : null;
  function procedural() {
    if (!document.documentElement) return;
    cfg.procedural.forEach(function (filter) {
      var found;
      try { found = matches(filter); } catch (e) { return; }
      found.forEach(function (el) {
        // Hiding once is enough; the other actions are repeated, because
        // pages put attributes and classes back.
        if (!filter.action && handled) { if (handled.has(el)) return; handled.add(el); }
        try { act(el, filter.action); } catch (e) {}
      });
    });
  }

  // 4. The lists' general rules ("hide anything with class ad-banner") are
  // too many to hand to every page. The page says which classes and ids it
  // really uses, and the app answers with the rules for those.
  var seenClasses = {}, seenIds = {}, newClasses = [], newIds = [];
  function note(el) {
    var id = el.id;
    if (id && typeof id === 'string' && !seenIds['$' + id]) { seenIds['$' + id] = 1; newIds.push(id); }
    var list = el.classList;
    if (!list) return;
    for (var k = 0; k < list.length; k++) {
      var name = list[k];
      if (!seenClasses['$' + name]) { seenClasses['$' + name] = 1; newClasses.push(name); }
    }
  }
  function scan(root) {
    if (!root || root.nodeType !== 1) return;
    note(root);
    var all = root.querySelectorAll('[id],[class]');
    for (var k = 0; k < all.length; k++) note(all[k]);
  }
  function report() {
    // In pieces the app accepts (it drops long messages unread).
    while (newClasses.length || newIds.length) {
      var message = { t: 'shield.seen', c: [], i: [] }, size = 0;
      while (size < 6000 && (newClasses.length || newIds.length)) {
        var from = newClasses.length ? newClasses : newIds;
        var name = from.shift();
        if (name.length > 200) continue;
        (from === newClasses ? message.c : message.i).push(name);
        size += name.length + 3;
      }
      post(message);
    }
  }

  var pending = 0;
  function work() {
    pending = 0;
    if (cfg.procedural.length) procedural();
    if (cfg.generic && top) report();
  }
  function soon() { if (!pending) pending = setTimeout(work, 60); }
  var watching = (cfg.generic && top) || cfg.procedural.length;
  if (watching) {
    try {
      new MutationObserver(function (records) {
        if (cfg.generic && top) {
          for (var r = 0; r < records.length; r++) {
            var record = records[r];
            if (record.type === 'attributes') note(record.target);
            else for (var n = 0; n < record.addedNodes.length; n++) scan(record.addedNodes[n]);
          }
        }
        soon();
      }).observe(document, { childList: true, subtree: true, attributes: true, attributeFilter: ['class', 'id'] });
    } catch (e) {}
    var whole = function () { if (cfg.generic && top) scan(document.documentElement); work(); };
    document.addEventListener('DOMContentLoaded', whole);
    addEventListener('load', whole);
  }

  // 5. The watch on YouTube's player. The lists above are what keeps ads
  // out; this is for the hours when YouTube has changed something and the
  // lists have not caught up yet. An ad that does start is muted and wound
  // to its end, and the app is told, so that it fetches newer lists at once.
  if (cfg.guard === 'youtube') {
    var muted = false, told = false;
    // The player by its id, the others from a list the engine keeps: a
    // look costs a few microseconds. Asking the whole page for the classes
    // took 0.5 to 0.7 ms on a watch page, three times a second (RESEARCH
    // 19.1).
    var players = document.getElementsByClassName('html5-video-player');
    var showing = function () {
      var main = document.getElementById('movie_player');
      if (main && (main.classList.contains('ad-showing') || main.classList.contains('ad-interrupting'))) return main;
      for (var n = 0; n < players.length; n++) if (players[n].classList.contains('ad-showing')) return players[n];
      return null;
    };
    setInterval(function () {
      var player = showing();
      var video = player ? player.querySelector('video') : null;
      if (!player || !video) {
        if (muted) {
          var main = document.querySelector('#movie_player video, .html5-video-player video');
          if (main) main.muted = false;
          muted = false;
        }
        told = false;
        return;
      }
      if (!video.muted) { video.muted = true; muted = true; }
      if (isFinite(video.duration) && video.duration > 0 && video.currentTime < video.duration - 0.2) {
        try { video.currentTime = video.duration; } catch (e) {}
      }
      var skip = player.querySelector('.ytp-skip-ad-button, .ytp-ad-skip-button, .ytp-ad-skip-button-modern');
      if (skip) { try { skip.click(); } catch (e) {} }
      if (!told) { told = true; post({ t: 'shield.slip', what: 'youtube-ad' }); }
    }, 300);

    // The wait YouTube orders. Where its advertisements are not shown,
    // YouTube tells the player to hold the video back for the time they
    // would have taken. A rule in the lists undoes that: the player asking
    // whether anyone listens for a "snackbar message" is the rule's sign of
    // the order, and at that sign it has the video loaded again in a way
    // that is not held back. But the rule's code rides on a script near the
    // end of YouTube's page, and the player starts from the head: on a fast
    // connection the sign has come before the rule listens, and the video
    // stands for the whole time (RESEARCH.md 4, D-061). So this listens
    // from the start of the page, and a sign that came while nobody else
    // listened is said once more when somebody does. All that follows is
    // the rule's own doing.
    var sign = 'onSnackbarMessage', maps = Map.prototype, none = new Map(), call = Reflect.apply;
    var listener = null, heard = '', since = 0, watched = '', ours = false;
    var video = function () { return location.pathname + ' ' + new URLSearchParams(location.search).get('v'); };
    // Held back is what the rule itself goes by: the player waits for data,
    // has none in store and no picture yet.
    var held = function () {
      ours = true;
      try {
        var player = document.getElementById('movie_player'), figures = player.getStatsForNerds();
        return player.getPlayerStateObject().isBuffering && figures.buffer_health_seconds === '0.00 s' && figures.resolution === '0x0';
      } catch (e) { return false; } finally { ours = false; }
    };
    var retell = function () {
      // The sign is kept only for a video that has been held back at every
      // look since: said of any other, the rule would have a video loaded
      // again that was about to play. Another video by now, or too long
      // ago: forgotten as well.
      if (!held() || video() !== heard || Date.now() - since > 20000) { heard = ''; return; }
      if (maps.has === listener) { setTimeout(retell, 50); return; }
      heard = '';
      ours = true;
      try { call(maps.has, none, [sign]); } catch (e) {}
      ours = false;
    };
    // With the order YouTube also puts up its notice "Experiencing
    // interruptions?" (in Vietnamese "Bạn đang gặp sự cố gây gián đoạn?").
    // The wait it speaks of is undone above, so the notice is kept out of
    // sight, for as long as it stands. It is told apart from the toasts a
    // person asks for (saved, copied) in two ways: by its words, in the
    // languages below, and in any language as the first toast that comes up
    // within a minute of the order without a click or a key just before it.
    // Each toast is judged when it comes up or changes its words, before it
    // is drawn. (Until preview 3 the toasts were hidden for fifteen seconds
    // from the order and shown again at the first click: a notice that
    // stood longer, or a click on the video, brought it back.)
    var notice = /experiencing interruptions|sự cố gây gián đoạn/i;
    var toasts = [document.getElementsByTagName('snackbar-container'), document.getElementsByTagName('tp-yt-paper-toast')];
    var expect = 0, acted = 0, judged = new WeakMap(), boxes = [];
    var mark = function (el, what) { if (el.getAttribute('data-skanpro') !== what) el.setAttribute('data-skanpro', what); };
    var unmark = function (el) { if (el.hasAttribute('data-skanpro')) el.removeAttribute('data-skanpro'); };
    rule('[data-skanpro="quiet"]', 'visibility:hidden!important');
    // While the notice is awaited, every toast is out of sight until it is
    // judged, so that none shows for a moment.
    var awaiting = null;
    var await_ = function (on) {
      try {
        if (!awaiting) {
          awaiting = new CSSStyleSheet();
          document.adoptedStyleSheets = document.adoptedStyleSheets.concat(awaiting);
        }
        awaiting.replaceSync(on ? 'snackbar-container:not([data-skanpro="shown"]), tp-yt-paper-toast:not([data-skanpro="shown"]) { visibility: hidden !important; }' : '');
      } catch (e) {}
    };
    var judge = function (el) {
      var text = (el.textContent || '').replace(/\s+/g, ' ').trim();
      var open = text !== '' && (el.nodeName !== 'TP-YT-PAPER-TOAST' || el.hasAttribute('opened') || el.classList.contains('paper-toast-open'));
      var key = open ? text : '';
      if (judged.get(el) === key) return;
      judged.set(el, key);
      if (!open) { unmark(el); return; }
      var now = Date.now();
      var asked = now - acted < 1500;
      if (notice.test(text) || (now < expect && !asked)) {
        mark(el, 'quiet');
        if (expect) { expect = 0; await_(false); }
        post({ t: 'shield.quiet' });
      } else {
        mark(el, 'shown');
      }
    };
    var watch = function () {
      for (var t = 0; t < toasts.length; t++) {
        for (var n = 0; n < toasts[t].length; n++) {
          var el = toasts[t][n];
          if (boxes.indexOf(el) >= 0) continue;
          boxes.push(el);
          try {
            new MutationObserver(judge.bind(null, el)).observe(el, { childList: true, subtree: true, characterData: true, attributes: true, attributeFilter: ['class', 'opened'] });
          } catch (e) {}
          judge(el);
        }
      }
    };
    var acting = function (e) { if (e.isTrusted) acted = Date.now(); };
    addEventListener('pointerdown', acting, true);
    addEventListener('keydown', acting, true);
    // YouTube makes its toast boxes once, some time after the page starts.
    var looks = 0;
    var look = function () { watch(); looks++; setTimeout(look, looks < 30 ? 1000 : 5000); };
    setTimeout(look, 1000);
    // The player gives the sign more than once for one order.
    var opened = 0;
    var expectNotice = function () {
      if (Date.now() - opened < 10000) return;
      opened = Date.now();
      expect = opened + 60000;
      await_(true);
      watch();
      var until = expect;
      var poll = function () {
        if (expect !== until) return;
        if (Date.now() >= until) { expect = 0; await_(false); return; }
        watch();
        setTimeout(poll, 250);
      };
      setTimeout(poll, 250);
    };
    listener = new Proxy(maps.has, { apply: function (has, map, args) {
      if (args[0] === sign && !ours) {
        if (cfg.hush !== false) expectNotice();
        var now = video();
        // Whoever undoes the order needs a second or two for it. A video
        // that is still held back after five has not been helped: the app
        // is told, once for a video, and looks for newer lists.
        if (now !== watched) {
          watched = now;
          setTimeout(function () { if (video() === now && held()) post({ t: 'shield.slip', what: 'youtube-wait' }); }, 5000);
        }
        if (maps.has === listener) {
          if (!heard) setTimeout(retell, 50);
          heard = now;
          since = Date.now();
        }
      }
      return call(has, map, args);
    } });
    maps.has = listener;
  }
})(/*HOST*/, /*CONFIG*/, function () {
// uBlock Origin's scriptlets look their shared settings up in this object
// (a log channel, the address of stand-in resources). We set none of them,
// but the object has to be there: without it the scriptlets stop at their
// first look.
var scriptletGlobals = {};
/*SCRIPTLETS*/
});
