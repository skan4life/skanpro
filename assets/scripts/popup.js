// An extension's window in SKANPro (D-079). Runs in that window's page
// before the page's own scripts.
//
// WebView2 gives every view a tab and a window of its own, and all of them
// are "active". An extension's window that asks for the tab in front (as
// nearly every one does) would find itself. Here the questions about the
// tab in front and the window in front are answered with the tab the
// person is looking at in SKANPro, which SKANPro names below (FRONT: its
// address, when it has one). The page also tells SKANPro how big it wants
// to be, as Chrome sizes an extension's window by its content.
(function () {
  'use strict';
  if (window.top !== window) return;
  var FRONT = /*FRONT*/null;
  try {
    Object.defineProperty(window, '__skanproExtShim', { value: 1 });
  } catch (e) {}

  var post = function (message) {
    try {
      window.ipc.postMessage(JSON.stringify(message));
    } catch (e) {}
  };

  // ---- Size: as wide as the content wants (at most 800 x 600, at least
  // 25 x 25, as in Chrome), measured without the window's own size
  // getting in the way.
  var last = '';
  var mutations = null;
  var measure = function () {
    var html = document.documentElement;
    if (!html || !document.body) return;
    var style = html.style;
    var before = style.getPropertyValue('width');
    var priority = style.getPropertyPriority('width');
    style.setProperty('width', 'max-content', 'important');
    var box = html.getBoundingClientRect();
    var body = document.body;
    var w = Math.ceil(box.width);
    var h = Math.ceil(Math.max(box.height, body.scrollHeight));
    if (before) style.setProperty('width', before, priority);
    else style.removeProperty('width');
    // The change of style just made and taken back is not news.
    if (mutations) mutations.takeRecords();
    var key = w + 'x' + h;
    if (key === last || w < 1 || h < 1) return;
    last = key;
    post({ kind: 'popup.size', w: w, h: h });
  };
  var queued = false;
  var soon = function () {
    if (queued) return;
    queued = true;
    requestAnimationFrame(function () {
      queued = false;
      measure();
    });
  };
  var watch = function () {
    measure();
    try {
      var sizes = new ResizeObserver(soon);
      sizes.observe(document.documentElement);
      if (document.body) sizes.observe(document.body);
    } catch (e) {}
    try {
      mutations = new MutationObserver(soon);
      mutations.observe(document.documentElement, { childList: true, subtree: true, characterData: true, attributes: true, attributeFilter: ['class', 'style', 'hidden', 'open'] });
    } catch (e) {}
    if (document.fonts && document.fonts.ready) document.fonts.ready.then(soon);
  };
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', watch);
  else watch();
  addEventListener('load', soon);

  // ---- Closing: Escape, and the page closing itself.
  addEventListener('keydown', function (e) {
    if (e.key === 'Escape' && !e.defaultPrevented) post({ kind: 'popup.close' });
  });
  var close = window.close;
  try {
    window.close = function () {
      post({ kind: 'popup.close' });
      return close.call(window);
    };
  } catch (e) {}

  // ---- The tab in front.
  var api = window.chrome;
  if (!api || !api.tabs || !api.tabs.query) return;
  var tabs = api.tabs;
  var windows = api.windows;
  var originalQuery = tabs.query.bind(tabs);
  var originalCurrent = tabs.getCurrent ? tabs.getCurrent.bind(tabs) : null;
  var CURRENT = windows && typeof windows.WINDOW_ID_CURRENT === 'number' ? windows.WINDOW_ID_CURRENT : -2;

  var ask = function (fn, args) {
    return new Promise(function (resolve, reject) {
      try {
        fn.apply(null, args.concat([function (value) {
          var error = api.runtime && api.runtime.lastError;
          if (error) reject(new Error(error.message));
          else resolve(value);
        }]));
      } catch (e) {
        reject(e);
      }
    });
  };
  // A function of ours that answers both ways, as the browser's own do:
  // with a promise, or through a callback given last.
  var both = function (fn) {
    return function () {
      var args = Array.prototype.slice.call(arguments);
      var callback = typeof args[args.length - 1] === 'function' ? args.pop() : null;
      var answer = fn.apply(null, args);
      if (!callback) return answer;
      answer.then(function (value) {
        callback(value);
      }, function (e) {
        console.error(e);
        callback(undefined);
      });
    };
  };
  var replace = function (on, name, fn) {
    try {
      Object.defineProperty(on, name, { value: fn, configurable: true, writable: true });
    } catch (e) {
      try {
        on[name] = fn;
      } catch (e2) {}
    }
  };

  // This window's own tab, which Chrome would not have: left out of every
  // answer.
  var own = originalCurrent ? ask(originalCurrent, []).then(function (tab) {
    return tab ? tab.id : null;
  }, function () {
    return null;
  }) : Promise.resolve(null);
  var others = function (list) {
    return own.then(function (id) {
      return (list || []).filter(function (tab) {
        return tab.id !== id;
      });
    });
  };
  // The tab in front: the one at SKANPro's address (an extension that may
  // not read addresses sees none), and of those the one shown last.
  var front = function () {
    return ask(originalQuery, [{}]).then(others).then(function (list) {
      var address = FRONT && FRONT.url;
      var same = address ? list.filter(function (tab) {
        return (tab.url || tab.pendingUrl) === address;
      }) : [];
      var pool = same.length ? same : list;
      pool.sort(function (a, b) {
        return (b.lastAccessed || 0) - (a.lastAccessed || 0);
      });
      return pool[0] || null;
    });
  };

  replace(tabs, 'query', both(function (info) {
    info = info || {};
    var aboutWindow = info.currentWindow === true || info.lastFocusedWindow === true || info.windowId === CURRENT;
    var aboutFront = info.active === true || info.highlighted === true;
    var notFront = info.active === false || info.highlighted === false;
    if (!aboutWindow && !aboutFront && !notFront) return ask(originalQuery, [info]).then(others);
    var rest = {};
    Object.keys(info).forEach(function (key) {
      if (key === 'currentWindow' || key === 'lastFocusedWindow' || key === 'active' || key === 'highlighted') return;
      if (key === 'windowId' && info.windowId === CURRENT) return;
      rest[key] = info[key];
    });
    return Promise.all([ask(originalQuery, [rest]).then(others), front()]).then(function (got) {
      var list = got[0];
      var tab = got[1];
      var isFront = function (t) {
        return tab !== null && t.id === tab.id;
      };
      if (aboutFront) return list.filter(isFront);
      if (notFront) return list.filter(function (t) {
        return !isFront(t);
      });
      // The window in front holds every tab of SKANPro's.
      return list;
    });
  }));

  // An extension's window is no tab, in Chrome.
  if (originalCurrent) replace(tabs, 'getCurrent', both(function () {
    return Promise.resolve(undefined);
  }));

  if (windows && windows.get) {
    var originalGet = windows.get.bind(windows);
    var frontWindow = function (info) {
      return front().then(function (tab) {
        if (!tab) return ask(originalGet, [CURRENT, info || {}]);
        return ask(originalGet, [tab.windowId, {}]).then(function (win) {
          if (!info || !info.populate) return win;
          return ask(originalQuery, [{}]).then(others).then(function (list) {
            win.tabs = list;
            return win;
          });
        });
      });
    };
    if (windows.getCurrent) replace(windows, 'getCurrent', both(frontWindow));
    if (windows.getLastFocused) replace(windows, 'getLastFocused', both(frontWindow));
  }
})();
