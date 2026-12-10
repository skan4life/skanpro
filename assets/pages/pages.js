// Runs in SKANPro's own pages. The app owns all data: a page says hello and
// the app answers by calling window.__skanproBoot(data) with the strings of
// the current language, the theme and whatever the page shows. A setting is
// changed by posting the change; the app validates it and boots the page
// again with the result.
(function () {
  'use strict';

  var root = document.documentElement;
  var page = document.body.dataset.page;
  var state = null;

  function post(message) {
    try { window.ipc.postMessage(JSON.stringify(message)); } catch (e) { /* not inside SKANPro */ }
  }

  function t(key, vars) {
    var s = (state && state.strings[key]) || key;
    if (vars) {
      Object.keys(vars).forEach(function (name) { s = s.split('{' + name + '}').join(vars[name]); });
    }
    return s;
  }

  function applyTheme() {
    var theme = state.theme;
    root.dataset.theme = theme.dark ? 'dark' : 'light';
    ['bg', 'surface', 'ink', 'ink2', 'ink3', 'hairline', 'hover', 'accent', 'danger'].forEach(function (name) {
      root.style.setProperty('--' + name, theme[name]);
    });
    root.style.setProperty('--on-accent', theme.on_accent);
    if (state.settings.reduce_motion) root.dataset.reduceMotion = '1'; else delete root.dataset.reduceMotion;
  }

  function applyStrings() {
    root.lang = state.lang;
    document.title = t(root.dataset.title || 'app.name');
    document.querySelectorAll('[data-i18n]').forEach(function (el) { el.textContent = t(el.dataset.i18n); });
    document.querySelectorAll('[data-i18n-label]').forEach(function (el) { el.setAttribute('aria-label', t(el.dataset.i18nLabel)); });
    document.querySelectorAll('[data-i18n-placeholder]').forEach(function (el) { el.placeholder = t(el.dataset.i18nPlaceholder); });
  }

  var render = {};

  var SVG = 'http://www.w3.org/2000/svg';
  function cross() {
    var svg = document.createElementNS(SVG, 'svg');
    svg.setAttribute('viewBox', '0 0 10 10');
    svg.setAttribute('aria-hidden', 'true');
    var path = document.createElementNS(SVG, 'path');
    path.setAttribute('d', 'M1.5 1.5l7 7M8.5 1.5l-7 7');
    svg.append(path);
    return svg;
  }

  render.newtab = function () {
    var engine = state.engines.filter(function (e) { return e.id === state.settings.search_engine; })[0];
    document.getElementById('q').placeholder = t('address.placeholder', { engine: engine ? engine.name : 'Google' });

    var grid = document.getElementById('sites');
    grid.textContent = '';
    state.sites.forEach(function (site) {
      var cell = document.createElement('div');
      cell.className = 'site';
      var link = document.createElement('a');
      link.href = site.url;
      link.title = site.title || site.name;
      link.draggable = false;
      var plate = document.createElement('span');
      plate.className = 'plate';
      var letter = document.createElement('span');
      letter.className = 'letter';
      letter.style.setProperty('--tint', site.tint);
      letter.textContent = site.letter;
      if (site.icon) {
        var img = document.createElement('img');
        img.alt = '';
        img.src = site.icon;
        // A broken icon shows the letter instead.
        img.addEventListener('error', function () { img.replaceWith(letter); });
        plate.append(img);
      } else {
        plate.append(letter);
      }
      var name = document.createElement('span');
      name.className = 'name';
      name.textContent = site.name;
      link.append(plate, name);
      var drop = document.createElement('button');
      drop.type = 'button';
      drop.className = 'drop';
      drop.title = t('newtab.remove', { site: site.name });
      drop.setAttribute('aria-label', drop.title);
      drop.append(cross());
      drop.addEventListener('click', function () { removeSite(cell, site.name); });
      cell.append(link, drop);
      grid.append(cell);
    });
    var incognito = !!state.incognito;
    if (incognito) root.dataset.incognito = '1'; else delete root.dataset.incognito;
    document.getElementById('incognito').hidden = !incognito;
    // Shortcuts turned off in the settings (D-133): no tiles and no word
    // about them, only the eyes and the box.
    var shortcuts = state.settings.newtab_shortcuts !== false;
    grid.hidden = !shortcuts;
    document.getElementById('empty').hidden = incognito || !shortcuts || state.sites.length > 0;
    var blocked = state.blocked || 0;
    document.getElementById('status').textContent =
      blocked > 0 ? t('newtab.blocked', { n: new Intl.NumberFormat(state.lang).format(blocked) }) : '';
    if (eyes) eyes.boot(incognito);
    showWallpaper(state.wallpaper);
    // The first time: the caret waits in the search box, for when the
    // window hands the page the keyboard.
    // (Once the page shows: a hidden field takes no caret.)
    if (!booted) { booted = true; setTimeout(function () { document.getElementById('q').focus({ preventScroll: true }); }, 0); }
  };
  var booted = false;

  // The picture chosen in the settings (D-081). It comes in once it has
  // been decoded, so it never draws itself in bands; the same one is not
  // loaded twice when the page is booted again.
  function showWallpaper(w) {
    var img = document.getElementById('backdrop');
    var placed = document.getElementById('placed');
    var credit = document.getElementById('credit');
    var url = w && w.url ? w.url : '';
    // A store theme's picture (D-082) goes where the theme says, at its own
    // size, as on Chrome's new tab page; the others cover the page.
    var place = url && w.place ? w.place : null;
    var key = url + (place ? ' ' + [place.x, place.y, place.repeat, place.scale].join(' ') : '');
    if (img.dataset.url !== key) {
      img.dataset.url = key;
      delete root.dataset.wallpaper;
      placed.style.backgroundImage = '';
      placeMascot(null);
      if (url) {
        var probe = place ? new Image() : img;
        // The app writes down how wide it came (0: it did not), which the
        // smoke tests read.
        probe.onload = function () {
          if (img.dataset.url !== key) return;
          if (place) {
            placed.style.backgroundImage = 'url("' + url + '")';
            placed.style.backgroundPosition = place.x + ' ' + place.y;
            placed.style.backgroundRepeat = place.repeat;
            placed.style.backgroundSize = place.scale === 2 ? Math.round(probe.naturalWidth / 2) + 'px auto' : 'auto';
          }
          // A theme's picture keeps the theme's own colours for the words
          // ("placed"); the others take light words on a veil ("1").
          root.dataset.wallpaper = place ? 'placed' : '1';
          placeMascot({ picture: probe, place: place });
          post({ t: 'wallpaper.drawn', w: probe.naturalWidth });
        };
        probe.onerror = function () { if (img.dataset.url === key) post({ t: 'wallpaper.drawn', w: 0 }); };
        probe.src = url;
        if (place) img.removeAttribute('src');
      } else {
        img.removeAttribute('src');
      }
    }
    var said = w && w.credit && w.credit.text ? w.credit.text : '';
    credit.textContent = said;
    credit.title = said;
    if (w && w.credit && w.credit.link) credit.href = w.credit.link; else credit.removeAttribute('href');
    credit.hidden = !said;
  }

  // A tile taken off: it shrinks away, the app forgets it and boots the
  // page again; "Undo" puts it back for as long as the note shows.
  var toastTimer = 0;
  var undoSite = null;
  function removeSite(cell, site) {
    var r = cell.getBoundingClientRect();
    if (eyes) eyes.oops(r.left + r.width / 2, r.top + r.height / 2);
    cell.classList.add('leaving');
    setTimeout(function () { post({ t: 'newtab.hide', site: site }); }, reduced() ? 0 : 150);
    undoSite = site;
    document.getElementById('toast-text').textContent = t('newtab.removed', { site: site });
    var toast = document.getElementById('toast');
    toast.hidden = true;
    void toast.offsetWidth;
    toast.hidden = false;
    clearTimeout(toastTimer);
    toastTimer = setTimeout(function () { toast.hidden = true; undoSite = null; }, 6000);
  }

  function reduced() {
    return !!root.dataset.reduceMotion || matchMedia('(prefers-reduced-motion: reduce)').matches;
  }

  // ----- where the logo sits (D-132) -----
  // With a picture behind the page the logo leaves its home above the
  // search box for a perch at the top, so that it is neither lost in the
  // picture nor in its way: in the middle, or on the side where the picture
  // is clearly calmer. Its home keeps its room; the search box stays put.
  var perchedOn = null;
  function placeMascot(on) {
    var svg = document.getElementById('mascot');
    if (!svg) return;
    var before = svg.getBoundingClientRect();
    perchedOn = on;
    if (!on) {
      if (!root.dataset.perch) return;
      delete root.dataset.perch;
      delete svg.dataset.perch;
    } else {
      var spot = calmest(on);
      root.style.setProperty('--perch-x', spot.x + 'px');
      svg.dataset.perch = spot.name;
      if (root.dataset.perch) { if (eyes) eyes.moved(before, false); return; }
      root.dataset.perch = '1';
    }
    if (eyes) eyes.moved(before, true);
  }

  // How busy the picture is under each place the logo could perch: the
  // mean change of brightness between neighbouring points of a copy at an
  // eighth of the page's size, drawn as the page shows it. Done once per
  // picture (and per window size), on about 15 000 points.
  function calmest(on) {
    var W = innerWidth, H = innerHeight;
    var spots = W < 640 ? [['middle', 0.5]] : [['middle', 0.5], ['left', 0.2], ['right', 0.8]];
    var STEP = 8, cw = Math.max(2, Math.ceil(W / STEP)), ch = Math.max(2, Math.ceil(H / STEP));
    var scores;
    try {
      var c = document.createElement('canvas');
      c.width = cw; c.height = ch;
      var g = c.getContext('2d', { willReadFrequently: true });
      drawAsShown(g, on, cw, ch);
      var px = g.getImageData(0, 0, cw, ch).data;
      var top = Math.round(12 / STEP), tall = Math.ceil(64 / STEP), half = Math.ceil(60 / STEP);
      scores = spots.map(function (spot) {
        var cx = Math.round(W * spot[1] / STEP);
        return busy(px, cw, ch, cx - half, top, cx + half, top + tall);
      });
    } catch (e) {
      // A picture that cannot be read: the middle.
      return { name: 'middle', x: W / 2 };
    }
    var best = 0;
    scores.forEach(function (v, i) { if (v < scores[best]) best = i; });
    if (scores[0] <= scores[best] * 1.35 + 0.004) best = 0;
    return { name: spots[best][0], x: Math.round(W * spots[best][1]), scores: scores };
  }
  function busy(px, cw, ch, x0, y0, x1, y1) {
    x0 = Math.max(0, x0); y0 = Math.max(0, y0); x1 = Math.min(cw - 1, x1); y1 = Math.min(ch - 1, y1);
    var lum = function (i) { return 0.2126 * px[i] + 0.7152 * px[i + 1] + 0.0722 * px[i + 2]; };
    var sum = 0, n = 0;
    for (var y = y0; y < y1; y++) {
      for (var x = x0; x < x1; x++) {
        var i = (y * cw + x) * 4, l = lum(i);
        sum += Math.abs(l - lum(i + 4)) + Math.abs(l - lum(i + cw * 4));
        n++;
      }
    }
    return n ? sum / n / 255 : 0;
  }
  // The picture as the page shows it: over the page's ground, covering the
  // page, or where and how a store theme says (D-082).
  function drawAsShown(g, on, cw, ch) {
    g.fillStyle = getComputedStyle(root).backgroundColor || '#000';
    g.fillRect(0, 0, cw, ch);
    var img = on.picture, iw = img.naturalWidth, ih = img.naturalHeight;
    if (!iw || !ih) return;
    var k = cw / innerWidth;
    var p = on.place;
    if (!p) {
      var s = Math.max(cw / iw, ch / ih);
      g.drawImage(img, (cw - iw * s) / 2, (ch - ih * s) / 2, iw * s, ih * s);
      return;
    }
    var w = iw * k / (p.scale === 2 ? 2 : 1), h = ih * k / (p.scale === 2 ? 2 : 1);
    if (w < 1 || h < 1) return;
    var at = function (word, room, size) {
      if (word === 'left' || word === 'top') return 0;
      if (word === 'right' || word === 'bottom') return room - size;
      var m = /^(-?[\d.]+)%$/.exec(word || '');
      if (m) return (room - size) * Number(m[1]) / 100;
      m = /^(-?[\d.]+)px$/.exec(word || '');
      if (m) return Number(m[1]) * k;
      return (room - size) / 2;
    };
    var x = at(p.x, cw, w), y = at(p.y, ch, h);
    var across = p.repeat === 'repeat' || p.repeat === 'repeat-x', down = p.repeat === 'repeat' || p.repeat === 'repeat-y';
    var xs = across ? [] : [x], ys = down ? [] : [y];
    if (across) for (var a = x - Math.ceil(x / w) * w; a < cw; a += w) xs.push(a);
    if (down) for (var b = y - Math.ceil(y / h) * h; b < ch; b += h) ys.push(b);
    xs.forEach(function (a) { ys.forEach(function (b) { g.drawImage(img, a, b, w, h); }); });
  }

  // ----- the eyes (D-072, D-132) -----
  // They look where the pointer is and at the text being typed, blink now
  // and then (and when pressed), droop when nobody has done anything for
  // 45 s and fall asleep after two minutes (a little sleepy at night),
  // smile when a search goes, go wide when the glasses are pulled (which
  // stretch, then spring back with a wobble), get dizzy when pressed four
  // times running, and put sunglasses on or off at a double click. Small
  // springs move everything; nothing runs while they are still, and
  // nothing moves at all with less motion asked for.
  var eyes = null;
  function bindEyes() {
    var svg = document.getElementById('mascot');
    var pupils = [svg.querySelector('.pupil.left'), svg.querySelector('.pupil.right')];
    var uppers = svg.querySelectorAll('.lid.upper'), lowers = svg.querySelectorAll('.lid.lower');
    var glare = svg.querySelector('.glare'), shades = svg.querySelector('.shades');
    // In the logo's units (1024 wide): how far the pupils may go, where the
    // lids are open and shut (pages.css has the open places too).
    var REACH_X = 36, REACH_Y = 26, UP_OPEN = -235, UP_SHUT = 78, LOW_OPEN = 150;
    var DROWSY = 45000, ASLEEP = 120000;
    function spring(v, k, d, eps) { return { v: v, s: 0, t: v, k: k, d: d, eps: eps, rest: v }; }
    var S = {
      x: spring(0, 170, 17, 0.05), y: spring(0, 170, 17, 0.05), size: spring(1, 300, 22, 0.002),
      up: spring(0, 900, 38, 0.002), low: spring(0, 420, 28, 0.002),
      bx: spring(0, 260, 15, 0.05), by: spring(0, 260, 15, 0.05), zoom: spring(1, 240, 19, 0.001),
      sx: spring(1, 520, 14, 0.001), sy: spring(1, 520, 14, 0.001),
      shade: spring(0, 220, 20, 0.002)
    };
    var names = Object.keys(S);
    var running = false, last = 0, dizzyFrom = 0, dizzyUntil = 0;
    var hour = new Date().getHours(), night = hour >= 23 || hour < 5;
    var mood = 'awake', lastActive = Date.now();
    var hold = null, presses = [], ownShades = null, incog = false;
    var blinkTimer = 0, moodTimer = 0, lidTimer = 0, away = 0;
    var measure = document.createElement('canvas').getContext('2d');

    // Still: less motion asked for, or lively eyes turned off (D-132).
    function calm() { return reduced() || !!(state && state.settings && state.settings.eyes_lively === false); }
    function baseLid() { return mood === 'asleep' ? 1 : mood === 'drowsy' ? 0.45 : night ? 0.16 : 0; }
    function draw(now) {
      var dz = now < dizzyUntil ? (now - dizzyFrom) / 1000 : -1;
      for (var i = 0; i < 2; i++) {
        var ox = S.x.v, oy = S.y.v;
        if (dz >= 0) {
          var a = dz * 9 + (i ? Math.PI : 0), r = 22 * Math.min(1, (dizzyUntil - now) / 400);
          ox += Math.cos(a) * r;
          oy += Math.sin(a) * r * 0.8;
        }
        pupils[i].style.transform = 'translate(' + ox.toFixed(2) + 'px,' + oy.toFixed(2) + 'px) scale(' + S.size.v.toFixed(3) + ')';
      }
      var u = 'translateY(' + (UP_OPEN + (UP_SHUT - UP_OPEN) * S.up.v).toFixed(1) + 'px)';
      uppers.forEach(function (el) { el.style.transform = u; });
      var l = 'translateY(' + (LOW_OPEN * (1 - S.low.v)).toFixed(1) + 'px)';
      lowers.forEach(function (el) { el.style.transform = l; });
      glare.style.opacity = Math.max(0, Math.min(1, Math.max(S.up.v, S.low.v) * 1.4)).toFixed(2);
      shades.style.opacity = Math.max(0, Math.min(1, S.shade.v * 1.6)).toFixed(2);
      shades.style.transform = 'translateY(' + (-560 * (1 - S.shade.v)).toFixed(1) + 'px)';
      svg.style.transform = 'translate(' + S.bx.v.toFixed(2) + 'px,' + S.by.v.toFixed(2) + 'px) scale(' +
        (S.zoom.v * S.sx.v).toFixed(4) + ',' + (S.zoom.v * S.sy.v).toFixed(4) + ')';
    }
    function step(now) {
      // (Made still while they moved: they stop where they rest.)
      if (calm()) { running = false; last = 0; return; }
      var dt = Math.min(0.034, last ? (now - last) / 1000 : 0.016);
      last = now;
      var still = now >= dizzyUntil;
      names.forEach(function (n) {
        var p = S[n];
        p.s += (p.k * (p.t - p.v) - p.d * p.s) * dt;
        p.v += p.s * dt;
        if (Math.abs(p.t - p.v) > p.eps || Math.abs(p.s) > p.eps * 10) still = false;
      });
      draw(now);
      if (still) { running = false; last = 0; return; }
      requestAnimationFrame(step);
    }
    function go() {
      if (calm()) return;
      if (!running) { running = true; requestAnimationFrame(step); }
    }
    // Look at a point of the page; `reach` 0 to 1, or by how far it is.
    // Not before the app has said whether less motion is wanted: the
    // engine moves the pointer by itself when the page first lays out.
    function look(x, y, reach) {
      if (!state || calm()) return;
      var r = svg.getBoundingClientRect();
      var dx = x - (r.left + r.width / 2), dy = y - (r.top + r.height * 0.44);
      var d = Math.sqrt(dx * dx + dy * dy) || 1;
      var k = reach != null ? reach : Math.min(1, d / (r.width * 1.6));
      S.x.t = dx / d * k * REACH_X;
      S.y.t = dy / d * k * REACH_Y;
      // Right over the glasses the pupils grow a little: curious.
      if (!hold) S.size.t = x >= r.left && x <= r.right && y >= r.top && y <= r.bottom ? 1.12 : 1;
      go();
    }
    function lids(up, low, ms) {
      clearTimeout(lidTimer);
      S.up.t = up;
      S.low.t = low;
      if (ms) lidTimer = setTimeout(function () { S.up.t = baseLid(); S.low.t = 0; go(); }, ms);
      go();
    }
    function blink() { lids(1, 0.12, 90); }
    function nextBlink() {
      clearTimeout(blinkTimer);
      if (document.hidden || calm()) return;
      blinkTimer = setTimeout(function () {
        if (mood !== 'asleep' && !hold) {
          blink();
          if (Math.random() < 0.18) setTimeout(blink, 260);
        }
        nextBlink();
      }, 2600 + Math.random() * 4200);
    }
    // Drowsy, then asleep, when nothing happens: one timer, set for when
    // the next step is due.
    function checkMood() {
      clearTimeout(moodTimer);
      if (document.hidden || calm()) return;
      var idle = Date.now() - lastActive;
      var next = idle >= ASLEEP ? 'asleep' : idle >= DROWSY ? 'drowsy' : 'awake';
      if (next !== mood) {
        mood = next;
        S.x.t = 0;
        S.y.t = mood === 'asleep' ? 4 : 10;
        lids(baseLid(), 0, 0);
      }
      if (mood !== 'asleep') moodTimer = setTimeout(checkMood, (mood === 'awake' ? DROWSY : ASLEEP) - idle + 50);
    }
    function active() {
      lastActive = Date.now();
      if (mood === 'awake') return;
      var was = mood;
      mood = 'awake';
      // Woken: wide eyes for a moment, then a blink.
      S.size.t = 0.86;
      lids(0, 0, 0);
      setTimeout(function () { S.size.t = 1; blink(); }, was === 'asleep' ? 380 : 200);
      checkMood();
    }
    function happy() {
      active();
      if (calm()) return;
      lids(0.32, 0.85, 700);
      S.size.t = 1.06;
      setTimeout(function () { S.size.t = 1; go(); }, 700);
    }
    function dizzy() {
      var now = performance.now();
      dizzyFrom = now;
      dizzyUntil = now + 1600;
      lids(0.3, 0, 1600);
    }

    addEventListener('pointermove', function (e) {
      active();
      clearTimeout(away);
      look(e.clientX, e.clientY);
    }, { passive: true });
    addEventListener('keydown', active, true);
    addEventListener('wheel', active, { passive: true });
    // When the pointer leaves the page the eyes keep looking that way for a
    // moment, then come back.
    document.documentElement.addEventListener('pointerleave', function () {
      clearTimeout(away);
      away = setTimeout(function () { if (mood === 'awake') { S.x.t = 0; S.y.t = 0; go(); } }, 2500);
    });
    document.addEventListener('visibilitychange', function () {
      if (document.hidden) { clearTimeout(blinkTimer); clearTimeout(moodTimer); return; }
      active();
      nextBlink();
      checkMood();
    });

    // A press squeezes the glasses a little and blinks; held and moved, it
    // pulls them (they follow less and less, like a rubber band, and stretch
    // toward the pointer); let go, they spring back.
    svg.addEventListener('pointerdown', function (e) {
      if (e.button !== 0) return;
      active();
      if (calm()) return;
      hold = { x: e.clientX, y: e.clientY, id: e.pointerId, moved: false };
      try { svg.setPointerCapture(e.pointerId); } catch (err) { /* gone already */ }
      svg.classList.add('held');
      S.sx.t = 0.94;
      S.sy.t = 0.94;
      blink();
      var now = Date.now();
      presses = presses.filter(function (at) { return now - at < 1400; });
      presses.push(now);
      if (presses.length >= 4) { presses = []; dizzy(); }
    });
    svg.addEventListener('pointermove', function (e) {
      if (!hold || e.pointerId !== hold.id) return;
      var dx = e.clientX - hold.x, dy = e.clientY - hold.y, d = Math.sqrt(dx * dx + dy * dy);
      if (!hold.moved && d < 5) return;
      hold.moved = true;
      var MAX = 30, f = d ? MAX * Math.tanh(d / (MAX * 2.2)) / d : 0;
      S.bx.t = dx * f;
      S.by.t = dy * f;
      var stretch = Math.min(0.12, d / 900), hx = Math.abs(dx) / (d || 1), hy = Math.abs(dy) / (d || 1);
      S.sx.t = 1 + stretch * hx - stretch * 0.5 * hy;
      S.sy.t = 1 + stretch * hy - stretch * 0.5 * hx;
      S.size.t = 0.82;
      lids(0, 0, 0);
    });
    var release = function (e) {
      if (!hold || (e && e.pointerId !== hold.id)) return;
      var pulled = hold.moved;
      hold = null;
      svg.classList.remove('held');
      S.bx.t = 0; S.by.t = 0; S.sx.t = 1; S.sy.t = 1; S.size.t = 1;
      go();
      if (pulled) setTimeout(blink, 160);
    };
    svg.addEventListener('pointerup', release);
    svg.addEventListener('pointercancel', release);
    svg.addEventListener('lostpointercapture', release);
    svg.addEventListener('dblclick', function (e) {
      e.preventDefault();
      var on = !(ownShades != null ? ownShades : incog);
      ownShades = on;
      svg.dataset.shades = on ? 'on' : 'off';
      S.shade.t = on ? 1 : 0;
      S.sy.t = 0.9;
      setTimeout(function () { S.sy.t = 1; go(); }, 90);
      go();
    });

    eyes = {
      boot: function (incognito) {
        incog = incognito;
        if (ownShades == null) { S.shade.v = S.shade.t = incognito ? 1 : 0; S.shade.s = 0; }
        if (calm()) svg.dataset.still = ''; else delete svg.dataset.still;
        if (calm()) {
          clearTimeout(blinkTimer);
          clearTimeout(moodTimer);
          blinkTimer = 0;
          names.forEach(function (n) { var p = S[n]; p.v = p.t = p.rest; p.s = 0; });
          [svg, shades, glare].concat(pupils, [].slice.call(uppers), [].slice.call(lowers)).forEach(function (el) { el.style.transform = ''; el.style.opacity = ''; });
          return;
        }
        if (!blinkTimer) nextBlink();
        checkMood();
      },
      // The logo went to its perch or came home (`before`: where it was):
      // it hops there, and looks about when a new picture came.
      moved: function (before, hop) {
        if (calm() || !before.width) return;
        svg.style.transform = '';
        var after = svg.getBoundingClientRect();
        if (!after.width) return;
        S.bx.v = before.left + before.width / 2 - (after.left + after.width / 2);
        S.by.v = before.top + before.height / 2 - (after.top + after.height / 2);
        S.zoom.v = before.width / after.width;
        S.bx.t = 0; S.by.t = 0; S.zoom.t = 1;
        draw(performance.now());
        go();
        if (hop) {
          S.size.t = 1.16;
          setTimeout(function () { S.size.t = 1; blink(); }, 450);
        }
      },
      // Following the caret in the search box.
      reading: function (input) {
        active();
        if (calm()) return;
        var r = input.getBoundingClientRect(), cs = getComputedStyle(input);
        measure.font = cs.fontWeight + ' ' + cs.fontSize + ' ' + cs.fontFamily;
        var end = input.selectionEnd == null ? input.value.length : input.selectionEnd;
        var x = Math.min(r.right - 4, r.left + measure.measureText(input.value.slice(0, end)).width - input.scrollLeft);
        look(x, r.top + r.height / 2, 0.85);
      },
      lookAt: function (x, y) { active(); look(x, y, 0.9); },
      happy: happy,
      oops: function (x, y) { active(); look(x, y, 1); blink(); }
    };
  }

  // ----- the history page -----
  var historyQuery = '';
  render.history = function () {
    var box = document.getElementById('history-q');
    // Booted again (a setting changed): keep what is being searched for.
    if (box.value.trim() !== '') { askHistory(box.value.trim(), 0); return; }
    showHistory(state.history, false);
  };
  function askHistory(q, offset) {
    historyQuery = q;
    post({ t: 'history.search', q: q, offset: offset });
  }
  window.__skanproHistory = function (data) {
    if (!state || data.q !== historyQuery) return;
    showHistory(data, data.offset > 0);
  };
  function dayName(date) {
    var today = new Date();
    var yesterday = new Date(today.getFullYear(), today.getMonth(), today.getDate() - 1);
    var long = new Intl.DateTimeFormat(state.lang, { weekday: 'long', day: 'numeric', month: 'long', year: date.getFullYear() !== today.getFullYear() ? 'numeric' : undefined }).format(date);
    if (date.toDateString() === today.toDateString()) return t('history.today') + ' – ' + long;
    if (date.toDateString() === yesterday.toDateString()) return t('history.yesterday') + ' – ' + long;
    return long.charAt(0).toUpperCase() + long.slice(1);
  }
  function showHistory(data, adding) {
    var days = document.getElementById('history-days');
    if (!adding) days.textContent = '';
    var clock = new Intl.DateTimeFormat(state.lang, { hour: '2-digit', minute: '2-digit' });
    var group = adding ? days.querySelector('.day:last-child .group') : null;
    var lastDay = adding && days.lastElementChild ? days.lastElementChild.dataset.day : '';
    data.items.forEach(function (visit) {
      var at = new Date(visit.last * 1000);
      var key = at.toDateString();
      if (key !== lastDay) {
        lastDay = key;
        var section = document.createElement('section');
        section.className = 'day';
        section.dataset.day = key;
        var h = document.createElement('h2');
        h.textContent = dayName(at);
        group = document.createElement('div');
        group.className = 'group';
        section.append(h, group);
        days.append(section);
      }
      var row = document.createElement('div');
      row.className = 'visit';
      var time = document.createElement('time');
      time.textContent = clock.format(at);
      var link = document.createElement('a');
      link.href = visit.url;
      link.draggable = false;
      var icon = document.createElement('span');
      icon.className = 'favicon';
      var letter = document.createElement('span');
      letter.className = 'letter';
      letter.style.setProperty('--tint', visit.tint);
      letter.textContent = visit.letter || '·';
      var src = data.icons[visit.site];
      if (src) {
        var img = document.createElement('img');
        img.alt = '';
        img.src = src;
        img.addEventListener('error', function () { img.replaceWith(letter); });
        icon.append(img);
      } else {
        icon.append(letter);
      }
      var title = document.createElement('span');
      title.className = 'title';
      title.textContent = visit.title || visit.url;
      var host = document.createElement('span');
      host.className = 'host';
      host.textContent = visit.site;
      link.append(icon, title, host);
      var drop = document.createElement('button');
      drop.type = 'button';
      drop.className = 'drop';
      drop.title = t('history.remove');
      drop.setAttribute('aria-label', t('history.remove'));
      drop.append(cross());
      drop.addEventListener('click', function () {
        post({ t: 'history.remove', url: visit.url });
        row.classList.add('leaving');
        setTimeout(function () {
          var g = row.parentElement;
          row.remove();
          if (g && !g.children.length) g.parentElement.remove();
          if (!days.children.length) showEmpty();
        }, reduced() ? 0 : 180);
      });
      row.append(time, link, drop);
      group.append(row);
    });
    var more = document.getElementById('history-more');
    more.hidden = !data.more;
    more.dataset.next = String(data.offset + data.items.length);
    if (!days.children.length) showEmpty(); else document.getElementById('history-empty').hidden = true;
  }
  function showEmpty() {
    var empty = document.getElementById('history-empty');
    empty.textContent = historyQuery ? t('history.none_found', { q: historyQuery }) : t('history.empty');
    empty.hidden = false;
  }
  function bindHistory() {
    var box = document.getElementById('history-q');
    var timer = 0;
    box.addEventListener('input', function () {
      clearTimeout(timer);
      timer = setTimeout(function () { askHistory(box.value.trim(), 0); }, 120);
    });
    document.getElementById('history-more').addEventListener('click', function (e) {
      askHistory(historyQuery, Number(e.currentTarget.dataset.next));
    });
  }

  // ----- the downloads page -----
  // While something downloads the app sends the list again, at most every
  // 0.4 s. Rows are kept and changed in place, so a press, the pointer and
  // the bars' motion are not lost to each update.
  var downloadsQuery = '';
  var downloadRows = {};
  var downloadsGone = {};
  var downloadsShown = false;
  render.downloads = function () {
    // Booted (again): new words, so new rows.
    downloadRows = {};
    downloadsShown = false;
    document.getElementById('downloads-days').textContent = '';
    var q = document.getElementById('downloads-q').value.trim();
    downloadsQuery = q;
    // The app may still hold what an earlier page searched for.
    if (state.downloads.q !== q) { post({ t: 'downloads.search', q: q }); return; }
    showDownloads(state.downloads);
  };
  window.__skanproDownloads = function (data) {
    if (!state || data.q !== downloadsQuery) return;
    showDownloads(data);
  };

  // What can be done with a download, in the order the buttons stand.
  function downloadActions(item) {
    if (item.state === 'running') return item.can_pause ? ['pause', 'cancel'] : ['cancel'];
    if (item.state === 'paused') return ['resume', 'cancel'];
    if (item.state === 'done' && !item.missing) return ['show'];
    return ['retry'];
  }
  var ACTION_WORDS = { pause: 'downloads.pause', resume: 'downloads.resume', cancel: 'downloads.cancel', show: 'downloads.show_in_folder', retry: 'downloads.retry' };

  function arrowDown() {
    var svg = document.createElementNS(SVG, 'svg');
    svg.setAttribute('viewBox', '0 0 20 20');
    svg.setAttribute('aria-hidden', 'true');
    var path = document.createElementNS(SVG, 'path');
    path.setAttribute('d', 'M10 3.5v9M6 9l4 4 4-4M4.5 16.5h11');
    svg.append(path);
    return svg;
  }

  function newDownloadRow(item) {
    var row = document.createElement('div');
    row.className = 'dl';
    var file = document.createElement('button');
    file.type = 'button';
    file.className = 'dl-file';
    var kind = document.createElement('span');
    kind.className = 'kind';
    kind.setAttribute('aria-hidden', 'true');
    var text = document.createElement('span');
    text.className = 'text';
    var name = document.createElement('span');
    name.className = 'name';
    var bar = document.createElement('span');
    bar.className = 'bar';
    var fill = document.createElement('span');
    fill.className = 'fill';
    bar.append(fill);
    var line = document.createElement('span');
    line.className = 'line';
    var status = document.createElement('span');
    status.className = 'dl-status';
    var host = document.createElement('span');
    host.className = 'host';
    line.append(status, host);
    text.append(name, bar, line);
    file.append(kind, text);
    var actions = document.createElement('span');
    actions.className = 'actions';
    var drop = document.createElement('button');
    drop.type = 'button';
    drop.className = 'drop';
    drop.title = t('downloads.remove');
    drop.setAttribute('aria-label', t('downloads.remove'));
    drop.append(cross());
    row.append(file, actions, drop);
    var parts = { id: item.id, row: row, file: file, kind: kind, name: name, fill: fill, status: status, host: host, actions: actions, drop: drop, state: '', key: null, ext: null };
    file.addEventListener('click', function () {
      if (row.dataset.state === 'done' && !row.classList.contains('missing')) post({ t: 'downloads.open', id: parts.id });
    });
    // The row slides away first; the app hears of it once it has gone, so
    // an update meanwhile does not cut the slide short.
    drop.addEventListener('click', function () {
      if (parts.leaving) return;
      parts.leaving = true;
      row.classList.add('leaving');
      setTimeout(function () {
        downloadsGone[parts.id] = true;
        post({ t: 'downloads.remove', id: parts.id });
        var group = row.parentElement;
        row.remove();
        delete downloadRows[parts.id];
        if (group && !group.children.length) group.parentElement.remove();
        if (!document.getElementById('downloads-days').children.length) showDownloadsEmpty();
      }, reduced() ? 0 : 180);
    });
    // A row is laid out again when the list changes; what it did once
    // (arrive, land) must not play again then.
    row.addEventListener('animationend', function (e) {
      if (e.animationName === 'dl-arrive') row.classList.remove('arriving');
      if (e.animationName === 'dl-land') row.classList.remove('landed');
    });
    downloadRows[item.id] = parts;
    return parts;
  }

  function fillDownloadRow(p, item) {
    var row = p.row;
    var was = p.state;
    row.dataset.state = item.state;
    row.classList.toggle('missing', !!item.missing);
    row.classList.toggle('unknown', item.fraction == null);
    if (p.name.textContent !== item.name) p.name.textContent = item.name;
    p.status.textContent = item.status;
    p.host.textContent = item.host;
    if (p.ext !== item.ext) {
      p.ext = item.ext;
      p.kind.textContent = item.ext;
      if (!item.ext) p.kind.append(arrowDown());
    }
    p.kind.style.setProperty('--tint', item.tint);
    var openable = item.state === 'done' && !item.missing;
    p.file.disabled = !openable;
    p.file.title = openable ? t('downloads.open') : '';
    if (item.fraction != null) p.fill.style.transform = 'scaleX(' + Math.max(0.015, Math.min(1, item.fraction)) + ')';
    var wanted = downloadActions(item);
    var key = wanted.join(' ');
    if (p.key !== key) {
      p.key = key;
      p.actions.textContent = '';
      wanted.forEach(function (what) {
        var b = document.createElement('button');
        b.type = 'button';
        b.className = 'btn small' + (what === 'resume' || what === 'retry' ? ' tinted' : '');
        b.textContent = t(ACTION_WORDS[what]);
        b.addEventListener('click', function () {
          post({ t: 'downloads.' + what, id: p.id });
          if (what === 'show') return;
          // Until the app answers with the new state.
          b.disabled = true;
          setTimeout(function () { b.disabled = false; }, 1500);
        });
        p.actions.append(b);
      });
    }
    // A download that has just finished lands: its tile gives a little hop.
    if (was === 'running' && item.state === 'done') {
      row.classList.remove('landed');
      void row.offsetWidth;
      row.classList.add('landed');
    }
    p.state = item.state;
  }

  function showDownloads(data) {
    var days = document.getElementById('downloads-days');
    document.getElementById('downloads-where').textContent = t('downloads.saved_to', { folder: data.folder });
    var items = data.items.filter(function (item) { return !downloadsGone[item.id]; });
    var order = items.map(function (item) { return item.id; }).join(' ');
    if (order !== days.dataset.order) {
      // Something came, went or moved: lay the days out again, with the
      // rows there already moved rather than made anew.
      days.dataset.order = order;
      var keep = {};
      days.textContent = '';
      var lastDay = '';
      var group = null;
      items.forEach(function (item) {
        var at = new Date(item.started * 1000);
        var key = at.toDateString();
        if (key !== lastDay) {
          lastDay = key;
          var section = document.createElement('section');
          section.className = 'day';
          var h = document.createElement('h2');
          h.textContent = dayName(at);
          group = document.createElement('div');
          group.className = 'group';
          section.append(h, group);
          days.append(section);
        }
        var p = downloadRows[item.id];
        if (!p) {
          p = newDownloadRow(item);
          if (downloadsShown) p.row.classList.add('arriving');
        }
        keep[item.id] = p;
        group.append(p.row);
      });
      Object.keys(downloadRows).forEach(function (id) { if (!keep[id]) delete downloadRows[id]; });
    }
    items.forEach(function (item) { fillDownloadRow(downloadRows[item.id], item); });
    downloadsShown = true;
    var clearable = items.some(function (item) { return item.state !== 'running' && item.state !== 'paused'; });
    document.getElementById('downloads-clear').hidden = !clearable || downloadsQuery !== '';
    if (!items.length) showDownloadsEmpty(); else document.getElementById('downloads-empty').hidden = true;
  }
  function showDownloadsEmpty() {
    var empty = document.getElementById('downloads-empty');
    empty.textContent = downloadsQuery ? t('downloads.none_found', { q: downloadsQuery }) : t('downloads.empty.page');
    empty.hidden = false;
    document.getElementById('downloads-clear').hidden = true;
  }
  function bindDownloads() {
    var box = document.getElementById('downloads-q');
    var timer = 0;
    box.addEventListener('input', function () {
      clearTimeout(timer);
      timer = setTimeout(function () {
        downloadsQuery = box.value.trim();
        post({ t: 'downloads.search', q: downloadsQuery });
      }, 120);
    });
    document.getElementById('downloads-folder').addEventListener('click', function () { post({ t: 'downloads.folder' }); });
    document.getElementById('downloads-clear').addEventListener('click', function () {
      post({ t: 'downloads.clear' });
      say(t('downloads.cleared'));
    });
    // Back in sight: files may have been moved or deleted meanwhile.
    var looked = 0;
    var look = function () {
      if (document.hidden || Date.now() - looked < 2000) return;
      looked = Date.now();
      post({ t: 'downloads.look' });
    };
    document.addEventListener('visibilitychange', look);
    addEventListener('focus', look);
  }

  function get(object, path) {
    return path.split('.').reduce(function (o, key) { return o == null ? o : o[key]; }, object);
  }

  function fill(select, options, current) {
    select.textContent = '';
    options.forEach(function (o) {
      var option = document.createElement('option');
      option.value = String(o.value);
      option.textContent = o.label;
      select.append(option);
    });
    select.value = String(current);
  }

  render.settings = function () {
    var s = state.settings;
    var minutes = [15, 30, 60, 120].map(function (n) {
      var label = n < 60 ? t('settings.minutes', { n: n }) : n === 60 ? t('settings.hour') : t('settings.hours', { n: n / 60 });
      return { value: n, label: label };
    });
    fill(document.getElementById('language'), state.languages.map(function (l) { return { value: l.id, label: l.name }; }), s.language);
    fill(document.getElementById('search_engine'), state.engines.map(function (e) { return { value: e.id, label: e.name }; }), s.search_engine);
    fill(document.getElementById('discard_after_minutes'), minutes, s.discard_after_minutes);
    var zoom = state.zoom || { sites: [], defaults: [100] };
    fill(document.getElementById('zoom_default'), zoom.defaults.map(function (p) { return { value: p, label: p + '%' }; }), s.zoom.default);
    renderZoomSites(zoom.sites);
    renderPins(state.pins || { list: [], kept: false });

    document.querySelectorAll('[data-setting]').forEach(function (el) {
      var value = get(s, el.dataset.setting);
      if (el.classList.contains('seg')) {
        el.querySelectorAll('input').forEach(function (input) { input.checked = input.value === String(value); });
      } else if (el.type === 'checkbox') {
        el.checked = !!value;
      }
    });
    document.querySelectorAll('[data-needs]').forEach(function (el) { el.hidden = !state.features[el.dataset.needs]; });
    // How long before a sleeping tab lets go means nothing while tabs never sleep.
    document.getElementById('discard_after_minutes').disabled = !s.sleep_tabs;
    document.getElementById('discard-row').classList.toggle('dim', !s.sleep_tabs);
    document.getElementById('version').textContent = t('settings.about.version', { v: state.version });
    renderUpdate();
    document.getElementById('downloads-folder').textContent = state.downloads_folder || '';
    renderAccents();
    renderStoreTheme();
    renderWallpaper();
    renderShortcuts();
    document.querySelectorAll('.seg').forEach(placeThumb);
    if (state.features.shield && state.shield) renderShield();
    document.querySelectorAll('select').forEach(pick);
    renderDots();
    renderPreview();
    find();
    if (bubbleFor) showBubble(bubbleFor, bubblePinned, true);
  };

  // The sites with a size of their own (D-090), each with its size and a
  // way to forget it.
  function renderZoomSites(sites) {
    var list = document.getElementById('zoom-sites-list');
    list.textContent = '';
    sites.forEach(function (entry) {
      var item = document.createElement('li');
      var name = document.createElement('span');
      name.textContent = entry.site + ' ';
      var size = document.createElement('span');
      size.className = 'hint';
      size.textContent = entry.percent + '%';
      name.append(size);
      var button = document.createElement('button');
      button.type = 'button';
      button.className = 'btn small';
      button.textContent = t('settings.zoom_forget');
      button.addEventListener('click', function () {
        button.disabled = true;
        post({ t: 'zoom.forget', site: entry.site });
      });
      item.append(name, button);
      list.append(item);
    });
    document.getElementById('zoom-sites').hidden = sites.length === 0;
  }

  // The pinned shortcuts (D-093), each with its site's icon, its title and
  // site, and a way to take it away (not in an incognito window, which only
  // shows them).
  function renderPins(pins) {
    var list = document.getElementById('pins-list');
    list.textContent = '';
    pins.list.forEach(function (pin) {
      var item = document.createElement('li');
      var name = document.createElement('span');
      name.className = 'pin';
      var icon = document.createElement('img');
      icon.alt = '';
      icon.width = icon.height = 16;
      // (One without an icon keeps the icon's room: the titles stay in line.)
      if (pin.icon) icon.src = 'data:image/png;base64,' + pin.icon; else icon.style.visibility = 'hidden';
      var title = document.createElement('span');
      title.className = 'title';
      title.textContent = pin.title;
      var site = document.createElement('span');
      site.className = 'hint';
      site.textContent = pin.site;
      name.append(icon, title, site);
      item.append(name);
      if (pins.kept) {
        var button = document.createElement('button');
        button.type = 'button';
        button.className = 'btn small';
        button.textContent = t('settings.pins_remove');
        button.addEventListener('click', function () {
          button.disabled = true;
          post({ t: 'pins.remove', url: pin.url });
        });
        item.append(button);
      }
      list.append(item);
    });
    document.getElementById('pins-empty').hidden = pins.list.length > 0;
  }

  // The thumb under the chosen part of a segmented control. It slides to
  // a new choice (CSS springs it); the first time it is just put there.
  function placeThumb(seg) {
    var thumb = seg.querySelector('.thumb');
    var fresh = !thumb;
    if (fresh) {
      thumb = document.createElement('span');
      thumb.className = 'thumb';
      seg.prepend(thumb);
      seg.dataset.thumb = '1';
    }
    var chosen = seg.querySelector('input:checked');
    thumb.hidden = !chosen;
    if (!chosen) return;
    var label = chosen.parentElement;
    if (fresh) thumb.style.transition = 'none';
    thumb.style.width = label.offsetWidth + 'px';
    thumb.style.transform = 'translateX(' + label.offsetLeft + 'px)';
    if (fresh) { void thumb.offsetWidth; thumb.style.transition = ''; }
  }

  // A theme from the Chrome Web Store (D-082): which one is in use and a
  // way back, else where to find one. Its picture can be chosen again on
  // the new tab page's row while it is in use.
  function storeTheme() {
    return state.incognito ? null : state.settings.store_theme || null;
  }
  function renderStoreTheme() {
    var theme = storeTheme();
    document.getElementById('store-theme-hint').textContent = theme ? t('settings.store_theme.now', { name: theme.name }) : '';
    document.getElementById('store-theme-remove').hidden = !theme;
    document.getElementById('wallpaper-theme-choice').hidden = !(theme && theme.picture);
  }

  // The accent colours: the system's own, a few of ours, or any other.
  // None is chosen while a store theme gives the colours.
  var ACCENTS = ['#E5484D', '#F76B15', '#E2A336', '#30A46C', '#12A594', '#0090FF', '#6E56CF', '#D6409F'];
  function renderAccents() {
    var box = document.getElementById('accent');
    var current = storeTheme() ? null : (state.settings.accent || '').toUpperCase();
    box.textContent = '';
    var add = function (value, className, label) {
      var b = document.createElement('button');
      b.type = 'button';
      b.className = 'swatch' + (className ? ' ' + className : '');
      b.setAttribute('role', 'radio');
      b.setAttribute('aria-label', label);
      b.title = label;
      if (value) b.style.setProperty('--c', value);
      b.setAttribute('aria-checked', String(value === current));
      b.addEventListener('click', function () { post({ t: 'settings.set', key: 'accent', value: value }); });
      box.append(b);
      return b;
    };
    add('', 'system', t('settings.theme.system'));
    ACCENTS.forEach(function (c) { add(c, '', c); });
    var custom = current !== null && ACCENTS.indexOf(current) < 0 && current !== '';
    var other = document.createElement('label');
    other.className = 'swatch custom';
    other.title = t('settings.accent.custom');
    other.setAttribute('role', 'radio');
    other.setAttribute('aria-checked', String(custom));
    if (custom) { other.style.setProperty('--c', current); other.style.background = current; other.classList.remove('custom'); }
    var picker = document.createElement('input');
    picker.type = 'color';
    picker.value = custom ? current.toLowerCase() : '#888888';
    picker.setAttribute('aria-label', t('settings.accent.custom'));
    picker.addEventListener('change', function () { post({ t: 'settings.set', key: 'accent', value: picker.value.toUpperCase() }); });
    other.append(picker);
    box.append(other);
  }

  // The new tab page's picture: none, the day's (Bing's, with who took
  // it), or the person's own, which can be changed.
  var wallpaperBusy = false;
  function renderWallpaper() {
    var mode = state.settings.wallpaper;
    var w = state.wallpaper;
    var row = document.getElementById('wallpaper-row');
    row.hidden = mode === 'off' || !state.features.wallpaper;
    var preview = document.getElementById('wallpaper-preview');
    var url = w && w.url ? w.url : '';
    if (preview.dataset.url !== url) {
      preview.dataset.url = url;
      preview.hidden = true;
      if (url) {
        preview.onload = function () { preview.hidden = false; };
        preview.src = url;
      } else {
        preview.removeAttribute('src');
      }
    }
    var note = '';
    if (mode === 'daily') note = w && w.credit && w.credit.text ? w.credit.text : t('settings.wallpaper.waiting');
    document.getElementById('wallpaper-note').textContent = wallpaperBusy ? t('settings.wallpaper.working') : note;
    var choose = document.getElementById('wallpaper-choose');
    choose.hidden = mode !== 'own';
    choose.disabled = wallpaperBusy;
  }

  // The file the person chose becomes a JPEG no bigger than the screen
  // (the new tab page never shows more), turned the way the camera held
  // it, and goes to the app. A phone's photo is 20 times what is shown.
  function chooseWallpaper() {
    document.getElementById('wallpaper-file').click();
  }
  function takeWallpaperFile(file) {
    if (!file) return;
    wallpaperBusy = true;
    renderWallpaper();
    var failed = function () {
      wallpaperBusy = false;
      renderWallpaper();
      document.getElementById('wallpaper-note').textContent = t('settings.wallpaper.unreadable');
    };
    var draw = function (picture, width, height) {
      var dpr = window.devicePixelRatio || 1;
      var screenW = Math.max(1920, Math.min(3840, Math.round(screen.width * dpr)));
      var screenH = Math.max(1080, Math.min(2160, Math.round(screen.height * dpr)));
      var scale = Math.min(1, Math.max(screenW / width, screenH / height));
      var canvas = document.createElement('canvas');
      canvas.width = Math.max(1, Math.round(width * scale));
      canvas.height = Math.max(1, Math.round(height * scale));
      var g = canvas.getContext('2d');
      g.fillStyle = '#000';
      g.fillRect(0, 0, canvas.width, canvas.height);
      g.imageSmoothingQuality = 'high';
      g.drawImage(picture, 0, 0, canvas.width, canvas.height);
      var data = canvas.toDataURL('image/jpeg', 0.92);
      if (data.indexOf('data:image/jpeg;base64,') !== 0) { failed(); return; }
      wallpaperBusy = false;
      post({ t: 'wallpaper.own', data: data });
    };
    var drawn = function (picture, width, height) {
      try { draw(picture, width, height); } catch (err) { failed(); }
    };
    if (window.createImageBitmap) {
      createImageBitmap(file).then(function (bitmap) {
        drawn(bitmap, bitmap.width, bitmap.height);
        bitmap.close();
      }, failed);
      return;
    }
    var reader = new FileReader();
    reader.onerror = failed;
    reader.onload = function () {
      var img = new Image();
      img.onerror = failed;
      img.onload = function () { drawn(img, img.naturalWidth, img.naturalHeight); };
      img.src = reader.result;
    };
    reader.readAsDataURL(file);
  }

  // ----- The dot (i) of each row: what the setting does (D-100) -----
  // A row names its key in data-info. Its dot shows the key's ".hint" (what
  // it is), then for a switch what on (".on") and off (".off") do, or for
  // a choice what each one (".<choice>.info") does; the one in force is
  // ringed. A row whose strings say nothing gets no dot.
  var DOT = '<svg viewBox="0 0 10 10" aria-hidden="true"><circle cx="5" cy="1.9" r="1.2"/><rect x="4.15" y="4" width="1.7" height="5.2" rx=".85"/></svg>';
  var bubbleFor = null, bubblePinned = false, bubbleTimer = 0, hoverTimer = 0;

  function has(key) {
    return !!(state && state.strings[key]);
  }

  // A hint written as one sentence "... On: what on does. Off: what off
  // does." (or Off first) gives its two cases too.
  function splitHint(text) {
    var marks = [t('settings.info.on') + ':', t('settings.info.off') + ':'];
    var at = marks.map(function (mark) {
      var i = text.indexOf(mark);
      while (i > 0 && !/\s/.test(text.charAt(i - 1))) i = text.indexOf(mark, i + 1);
      return i;
    });
    if (at[0] < 0 || at[1] < 0) return null;
    var first = Math.min(at[0], at[1]);
    var part = function (k) {
      var other = at[1 - k];
      return text.slice(at[k] + marks[k].length, other > at[k] ? other : text.length).trim();
    };
    return { what: text.slice(0, first).trim(), on: part(0), off: part(1) };
  }

  function infoOf(row) {
    var key = row.dataset.info;
    var info = { what: has(key + '.hint') ? t(key + '.hint') : '', cases: [] };
    var split = !has(key + '.on') && !has(key + '.off') && !row.dataset.infoOptions ? splitHint(info.what) : null;
    if (split) {
      var input = row.querySelector('input[type="checkbox"]');
      info.what = split.what;
      info.cases.push({ tag: t('settings.info.on'), on: true, text: split.on, now: !!input && input.checked });
      info.cases.push({ tag: t('settings.info.off'), text: split.off, now: !!input && !input.checked });
      return info;
    }
    if (row.dataset.infoOptions) {
      var chosen = row.querySelector('input:checked');
      row.dataset.infoOptions.split(' ').forEach(function (choice) {
        var input = row.querySelector('input[value="' + choice + '"]');
        if (!has(key + '.' + choice + '.info') || (input && input.closest('[hidden]'))) return;
        info.cases.push({ tag: t(key + '.' + choice), text: t(key + '.' + choice + '.info'), now: !!chosen && chosen.value === choice });
      });
    } else {
      var box = row.querySelector('input[type="checkbox"]');
      if (has(key + '.on')) info.cases.push({ tag: t('settings.info.on'), on: true, text: t(key + '.on'), now: !!box && box.checked });
      if (has(key + '.off')) info.cases.push({ tag: t('settings.info.off'), text: t(key + '.off'), now: !!box && !box.checked });
    }
    return info;
  }

  // A row written as before D-100 (name and hint side by side, as other
  // work may still add them) is taken into the new look: its name gets
  // the dot and its hint moves behind it (kept in the page, hidden, for
  // whatever reads it there).
  function adoptRows() {
    document.querySelectorAll('.group > .row:not([data-info])').forEach(function (row) {
      var hint = row.querySelector('.hint[data-i18n]');
      if (!hint || !/\.hint$/.test(hint.dataset.i18n)) return;
      var key = hint.dataset.i18n.slice(0, -5);
      var name = row.querySelector('[data-i18n="' + key + '"]');
      if (!name) return;
      name.classList.add('name');
      row.dataset.info = key;
      hint.hidden = true;
    });
  }

  function renderDots() {
    adoptRows();
    document.querySelectorAll('[data-info]').forEach(function (row) {
      var dot = row.querySelector('.dot');
      if (!dot) {
        var name = row.querySelector('.name');
        if (!name) return;
        var label = document.createElement('span');
        label.className = 'label';
        name.replaceWith(label);
        label.append(name);
        // Not a <button>: inside a row's <label> the first button would
        // become what the label works, in place of the switch.
        dot = document.createElement('span');
        dot.setAttribute('role', 'button');
        dot.tabIndex = 0;
        dot.className = 'dot';
        dot.innerHTML = DOT;
        dot.setAttribute('aria-expanded', 'false');
        label.append(dot);
      }
      var info = infoOf(row);
      dot.hidden = !info.what && info.cases.length === 0;
      dot.setAttribute('aria-label', t('settings.info', { name: row.querySelector('.name').textContent }));
    });
  }

  function showBubble(dot, pinned, again) {
    var row = dot.closest('[data-info]');
    var bubble = document.getElementById('bubble');
    if (!row || row.closest('[hidden]') || dot.hidden) { hideBubble(); return; }
    var info = infoOf(row);
    bubble.textContent = '';
    if (info.what) {
      var p = document.createElement('p');
      p.textContent = info.what;
      bubble.append(p);
    }
    info.cases.forEach(function (c) {
      var line = document.createElement('div');
      line.className = 'case';
      var tag = document.createElement('span');
      tag.className = 'tag' + (c.on ? ' on' : '') + (c.now ? ' now' : '');
      tag.textContent = c.tag;
      var text = document.createElement('span');
      text.textContent = c.text;
      line.append(tag, text);
      bubble.append(line);
    });
    if (bubbleFor && bubbleFor !== dot) bubbleFor.setAttribute('aria-expanded', 'false');
    bubbleFor = dot;
    bubblePinned = pinned;
    dot.setAttribute('aria-expanded', 'true');
    dot.setAttribute('aria-describedby', 'bubble');
    bubble.hidden = false;
    if (!again) {
      bubble.style.animation = 'none';
      void bubble.offsetWidth;
      bubble.style.animation = '';
    }
    // Under the dot, its left edge a little before it; above, where there
    // is no room below.
    var r = dot.getBoundingClientRect();
    var w = bubble.offsetWidth, h = bubble.offsetHeight;
    var left = Math.max(12, Math.min(r.left - 14, innerWidth - w - 12));
    var below = r.bottom + 8 + h <= innerHeight - 12;
    var top = below ? r.bottom + 8 : Math.max(12, r.top - 8 - h);
    bubble.style.left = left + 'px';
    bubble.style.top = top + 'px';
    bubble.style.setProperty('--ox', (r.left + r.width / 2 - left) + 'px');
    bubble.style.setProperty('--oy', below ? '0px' : h + 'px');
  }

  function hideBubble() {
    clearTimeout(bubbleTimer);
    clearTimeout(hoverTimer);
    var bubble = document.getElementById('bubble');
    if (bubble) bubble.hidden = true;
    if (bubbleFor) {
      bubbleFor.setAttribute('aria-expanded', 'false');
      bubbleFor.removeAttribute('aria-describedby');
    }
    bubbleFor = null;
    bubblePinned = false;
  }

  // A press pins the words open (another press, Esc, or a press elsewhere
  // puts them away); the pointer resting on the dot shows them while it
  // stays on the dot or the words; the keyboard shows them on focus.
  function bindDots() {
    var bubble = document.getElementById('bubble');
    var later = function () {
      clearTimeout(bubbleTimer);
      bubbleTimer = setTimeout(function () { if (!bubblePinned) hideBubble(); }, 180);
    };
    document.addEventListener('click', function (e) {
      var dot = e.target.closest && e.target.closest('.dot');
      if (!dot) return;
      // The dot sits in the row's label: its press is not the switch's.
      e.preventDefault();
      e.stopPropagation();
      clearTimeout(hoverTimer);
      if (bubbleFor === dot && bubblePinned) hideBubble();
      else showBubble(dot, true, bubbleFor === dot);
    }, true);
    document.addEventListener('pointerover', function (e) {
      if (e.pointerType !== 'mouse') return;
      var dot = e.target.closest && e.target.closest('.dot');
      if (dot) {
        clearTimeout(bubbleTimer);
        if (bubbleFor === dot) return;
        clearTimeout(hoverTimer);
        hoverTimer = setTimeout(function () { if (!bubblePinned || !bubbleFor) showBubble(dot, false); }, bubbleFor ? 60 : 320);
      } else if (e.target.closest && e.target.closest('#bubble')) {
        clearTimeout(bubbleTimer);
      }
    });
    document.addEventListener('pointerout', function (e) {
      if (e.pointerType !== 'mouse') return;
      var from = e.target.closest && e.target.closest('.dot, #bubble');
      if (!from) return;
      var to = e.relatedTarget && e.relatedTarget.closest && e.relatedTarget.closest('.dot, #bubble');
      if (to === from) return;
      clearTimeout(hoverTimer);
      if (bubbleFor && !bubblePinned) later();
    });
    document.addEventListener('pointerdown', function (e) {
      if (bubbleFor && !(e.target.closest && e.target.closest('.dot, #bubble'))) hideBubble();
    }, true);
    document.addEventListener('focusin', function (e) {
      if (e.target.classList && e.target.classList.contains('dot') && e.target.matches(':focus-visible')) showBubble(e.target, false);
    });
    document.addEventListener('focusout', function (e) {
      if (e.target === bubbleFor && !bubblePinned) later();
    });
    addEventListener('keydown', function (e) {
      if (e.key === 'Escape' && bubbleFor) {
        var dot = bubbleFor;
        hideBubble();
        dot.focus();
        e.preventDefault();
      } else if ((e.key === 'Enter' || e.key === ' ') && e.target.classList && e.target.classList.contains('dot')) {
        e.preventDefault();
        if (bubbleFor === e.target && bubblePinned) hideBubble();
        else showBubble(e.target, true, bubbleFor === e.target);
      }
    });
    // The words go along with their dot, and go when it leaves the window.
    addEventListener('scroll', function () {
      if (!bubbleFor) return;
      var r = bubbleFor.getBoundingClientRect();
      if (r.bottom < 70 || r.top > innerHeight) hideBubble();
      else showBubble(bubbleFor, bubblePinned, true);
    }, { passive: true });
    addEventListener('resize', function () { if (bubbleFor) hideBubble(); });
    bubble.addEventListener('pointerdown', function (e) { e.stopPropagation(); });
  }

  // ----- Searching the settings -----
  // Letters are compared without their marks, so "giam chuyen dong" finds
  // "Giảm chuyển động". A row matches by its name, what it shows, or what
  // its dot says; a part's name brings all of the part.
  function fold(text) {
    return String(text).normalize('NFD').replace(/[̀-ͯ]/g, '').replace(/[đĐ]/g, 'd').toLowerCase();
  }

  function rowWords(row) {
    var words = row.textContent;
    if (row.dataset.info) {
      var info = infoOf(row);
      words += ' ' + info.what + ' ' + info.cases.map(function (c) { return c.tag + ' ' + c.text; }).join(' ');
    }
    return fold(words);
  }

  function find() {
    var box = document.getElementById('find');
    var raw = box.value.trim();
    var q = fold(raw);
    if (q) root.dataset.finding = '1'; else delete root.dataset.finding;
    var any = false;
    document.querySelectorAll('.part').forEach(function (part) {
      var whole = !!q && fold(part.querySelector('h2').textContent).indexOf(q) >= 0;
      var some = false;
      part.querySelectorAll('.row').forEach(function (row) {
        var hit = !q || whole || rowWords(row).indexOf(q) >= 0;
        row.classList.toggle('miss', !hit);
        if (hit && !row.hidden && !row.closest('[hidden]')) some = true;
      });
      part.querySelectorAll('.group').forEach(function (group) {
        var empty = !!q && !Array.prototype.some.call(group.querySelectorAll('.row'), function (row) { return !row.classList.contains('miss') && !row.hidden; });
        group.classList.toggle('miss', empty);
        var head = group.previousElementSibling;
        if (head && head.tagName === 'H3') head.classList.toggle('miss', empty);
      });
      part.classList.toggle('miss', !!q && !some);
      var link = document.querySelector('.side .nav[href="#' + part.id + '"]');
      if (link) link.classList.toggle('miss', !!q && !some);
      if (some && !part.hidden) any = true;
    });
    var nothing = document.getElementById('nothing');
    nothing.hidden = !q || any;
    nothing.textContent = t('settings.find.none', { q: raw });
  }

  function bindFind() {
    var box = document.getElementById('find');
    box.addEventListener('input', function () {
      hideBubble();
      find();
      scrollTo(0, 0);
    });
    box.addEventListener('keydown', function (e) {
      if (e.key === 'Escape' && box.value) {
        box.value = '';
        find();
        e.preventDefault();
        e.stopPropagation();
      }
    });
  }

  // ----- A choice from a list -----
  // The select stays (hidden) and keeps the value; a button of ours shows
  // it and opens a menu of ours. Choosing sends the select's change, so
  // everything that listens to the select goes on as before.
  var CHEVRON = '<svg viewBox="0 0 10 6" aria-hidden="true"><path d="M1 1l4 4 4-4"/></svg>';
  var TICK = '<svg viewBox="0 0 14 14" aria-hidden="true"><path d="M3 7.4l2.6 2.6L11 4.5"/></svg>';
  var menu = null;

  function pick(select) {
    var button = document.getElementById(select.id + '-pick');
    if (!button) {
      select.classList.add('native');
      button = document.createElement('button');
      button.type = 'button';
      button.className = 'pick';
      button.id = select.id + '-pick';
      button.setAttribute('aria-haspopup', 'listbox');
      button.setAttribute('aria-expanded', 'false');
      button.innerHTML = '<span></span>' + CHEVRON;
      select.after(button);
      var label = document.querySelector('label[for="' + select.id + '"]');
      if (label) label.htmlFor = button.id;
      button.addEventListener('click', function () {
        if (menu && menu.owner === select) closeMenu();
        else openMenu(select, button);
      });
      button.addEventListener('keydown', function (e) {
        if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
          e.preventDefault();
          openMenu(select, button);
        }
      });
      select.addEventListener('change', function () { pick(select); });
    }
    var chosen = select.options[select.selectedIndex];
    button.firstChild.textContent = chosen ? chosen.textContent : '';
    button.disabled = select.disabled;
  }

  function closeMenu() {
    if (!menu) return;
    menu.button.setAttribute('aria-expanded', 'false');
    menu.remove();
    menu = null;
  }

  function openMenu(select, button) {
    closeMenu();
    hideBubble();
    var list = document.createElement('div');
    list.className = 'menu';
    list.setAttribute('role', 'listbox');
    list.tabIndex = -1;
    list.owner = select;
    list.button = button;
    var items = [];
    var active = Math.max(0, select.selectedIndex);
    var light = function (i) {
      active = i;
      items.forEach(function (item, n) { item.classList.toggle('active', n === i); });
      list.setAttribute('aria-activedescendant', items[i].id);
      items[i].scrollIntoView({ block: 'nearest' });
    };
    var choose = function (i) {
      if (i !== select.selectedIndex) {
        select.selectedIndex = i;
        select.dispatchEvent(new Event('change', { bubbles: true }));
      }
      pick(select);
      closeMenu();
      button.focus();
    };
    Array.prototype.forEach.call(select.options, function (option, i) {
      var item = document.createElement('div');
      item.className = 'option';
      item.id = select.id + '-option-' + i;
      item.setAttribute('role', 'option');
      item.setAttribute('aria-selected', String(i === select.selectedIndex));
      item.innerHTML = TICK;
      var words = document.createElement('span');
      words.textContent = option.textContent;
      item.append(words);
      item.addEventListener('pointermove', function () { if (active !== i) light(i); });
      item.addEventListener('click', function () { choose(i); });
      list.append(item);
      items.push(item);
    });
    list.addEventListener('keydown', function (e) {
      var next = { ArrowDown: active + 1, ArrowUp: active - 1, Home: 0, End: items.length - 1 }[e.key];
      if (next !== undefined) {
        e.preventDefault();
        light(Math.max(0, Math.min(items.length - 1, next)));
      } else if (e.key === 'Enter' || e.key === ' ') {
        e.preventDefault();
        choose(active);
      } else if (e.key === 'Escape' || e.key === 'Tab') {
        e.preventDefault();
        e.stopPropagation();
        closeMenu();
        button.focus();
      }
    });
    document.body.append(list);
    menu = list;
    button.setAttribute('aria-expanded', 'true');
    list.style.minWidth = button.getBoundingClientRect().width + 'px';
    placeMenu(true);
    light(active);
    list.focus({ preventScroll: true });
  }

  // Under the button, right edges in line; above it where there is no
  // room. It goes along when the page scrolls, and goes with the button.
  function placeMenu(first) {
    var r = menu.button.getBoundingClientRect();
    if (r.bottom < 0 || r.top > innerHeight) { closeMenu(); return; }
    var w = menu.offsetWidth, h = menu.offsetHeight;
    var left = Math.max(12, Math.min(r.right - w, innerWidth - w - 12));
    var below = first ? r.bottom + 6 + h <= innerHeight - 12 : !menu.classList.contains('up');
    menu.classList.toggle('up', !below);
    menu.style.left = left + 'px';
    menu.style.top = (below ? r.bottom + 6 : r.top - 6 - h) + 'px';
  }

  function bindMenus() {
    document.addEventListener('pointerdown', function (e) {
      if (menu && !menu.contains(e.target) && e.target !== menu.button && !menu.button.contains(e.target)) closeMenu();
    }, true);
    addEventListener('resize', closeMenu);
    addEventListener('scroll', function () { if (menu) placeMenu(false); }, { passive: true });
  }

  // ----- The small SKANPro at the top of Appearance -----
  // The dock's size and compactness, the new tab page's picture; the
  // colours come with the page's own. A press on a tab makes it the one in
  // front, as in the real dock.
  function renderPreview() {
    var preview = document.getElementById('preview');
    var s = state.settings;
    preview.dataset.dock = s.dock_size;
    if (s.dock_compact) preview.dataset.compact = '1'; else delete preview.dataset.compact;
    var w = state.wallpaper;
    var url = s.wallpaper !== 'off' && w && w.url ? w.url : '';
    var picture = document.getElementById('pv-picture');
    if (picture.dataset.url !== url) {
      picture.dataset.url = url;
      delete preview.dataset.picture;
      if (url) {
        picture.onload = function () { if (picture.dataset.url === url) preview.dataset.picture = '1'; };
        picture.src = url;
      } else {
        picture.removeAttribute('src');
      }
    }
  }

  function bindPreview() {
    var tabs = Array.prototype.slice.call(document.querySelectorAll('.pv-tab'));
    tabs.forEach(function (tab) {
      tab.addEventListener('click', function () {
        tabs.forEach(function (other) { other.classList.toggle('on', other === tab); });
      });
    });
  }

  // What the keys do, as in Chrome and Edge (keys.rs). Shown, not set.
  var SHORTCUTS = [
    ['new_tab', 'Ctrl+T', '⌘T'], ['new_incognito', 'Ctrl+Shift+N', '⌘⇧N'], ['reopen', 'Ctrl+Shift+T', '⌘⇧T'],
    ['close_tab', 'Ctrl+W', '⌘W'], ['next_tab', 'Ctrl+Tab', '⌃Tab'], ['prev_tab', 'Ctrl+Shift+Tab', '⌃⇧Tab'],
    ['tab_n', 'Ctrl+1 … 8', '⌘1 … 8'], ['last_tab', 'Ctrl+9', '⌘9'], ['address', 'Ctrl+L', '⌘L'],
    ['search', 'Ctrl+K', ''], ['back', 'Alt+←', '⌘['], ['forward', 'Alt+→', '⌘]'], ['reload', 'Ctrl+R', '⌘R'],
    ['home', 'Alt+Home', '⌘⇧H'], ['history', 'Ctrl+H', '⌘Y'], ['downloads', 'Ctrl+J', '⌘⇧J'],
    ['clear', 'Ctrl+Shift+Delete', '⌘⇧⌫'], ['find', 'Ctrl+F', '⌘F'], ['zoom', 'Ctrl + / −', '⌘ + / −'],
    ['zoom_reset', 'Ctrl+0', '⌘0'], ['print', 'Ctrl+P', '⌘P'], ['fullscreen', 'F11', '⌃⌘F'], ['mini', 'Alt+P', ''],
    ['pin', 'Ctrl+D', '⌘D'], ['pins_bar', 'Ctrl+Shift+B', '⌘⇧B'],
    ['menu', 'Alt+F', ''], ['tasks', 'Shift+Esc', ''], ['devtools', 'F12', '⌥⌘I'], ['quit', 'Ctrl+Shift+W', '⌘Q'],
  ];
  function renderShortcuts() {
    var list = document.getElementById('shortcut-list');
    var mac = state.platform === 'macos';
    list.textContent = '';
    SHORTCUTS.forEach(function (row) {
      var keys = mac ? row[2] : row[1];
      if (!keys) return;
      var line = document.createElement('div');
      line.className = 'row';
      var what = document.createElement('span');
      what.textContent = t('shortcut.' + row[0]);
      var kbd = document.createElement('kbd');
      (mac || / /.test(keys) ? [keys] : keys.split('+')).forEach(function (part) {
        var k = document.createElement('span');
        k.textContent = part.trim();
        kbd.append(k);
      });
      line.append(what, kbd);
      list.append(line);
    });
  }

  // The part of the settings in sight is the one lit in the list beside.
  function bindSide() {
    var links = Array.prototype.slice.call(document.querySelectorAll('.side .nav'));
    var pill = document.createElement('span');
    pill.className = 'pill';
    pill.style.opacity = '0';
    document.getElementById('side').append(pill);
    var lit = null;
    var place = function (jump) {
      if (!lit) return;
      if (jump) pill.style.transition = 'none';
      pill.style.width = lit.offsetWidth + 'px';
      pill.style.height = lit.offsetHeight + 'px';
      pill.style.transform = 'translate(' + lit.offsetLeft + 'px, ' + lit.offsetTop + 'px)';
      pill.style.opacity = '1';
      if (jump) { void pill.offsetWidth; pill.style.transition = ''; }
    };
    var light = function (id) {
      var first = !lit;
      var was = lit;
      links.forEach(function (a) {
        if (a.getAttribute('href') === '#' + id) { a.setAttribute('aria-current', 'true'); lit = a; } else a.removeAttribute('aria-current');
      });
      place(first);
      // The icon of the part that came into sight hops once.
      if (!first && lit !== was) {
        lit.classList.remove('hop');
        void lit.offsetWidth;
        lit.classList.add('hop');
      }
    };
    links.forEach(function (a) { a.addEventListener('animationend', function () { a.classList.remove('hop'); }); });
    addEventListener('resize', function () { place(true); });
    var seen = {};
    var watcher = new IntersectionObserver(function (entries) {
      entries.forEach(function (e) { seen[e.target.id] = e.isIntersecting ? e.intersectionRatio : 0; });
      var best = null;
      document.querySelectorAll('.part').forEach(function (part) { if (!best && seen[part.id] > 0) best = part.id; });
      if (best) light(best);
    }, { rootMargin: '-10% 0px -55% 0px', threshold: [0, 0.01, 0.5, 1] });
    document.querySelectorAll('.part').forEach(function (part) { watcher.observe(part); });
    addEventListener('hashchange', function () { var id = location.hash.slice(1); var part = document.getElementById(id); if (part) { part.scrollIntoView(); light(id); } });
    light('appearance');
  }

  var toastTimer2 = 0;
  function say(text) {
    var toast = document.getElementById('toast');
    if (!toast) return;
    document.getElementById('toast-text').textContent = text;
    toast.hidden = true;
    void toast.offsetWidth;
    toast.hidden = false;
    clearTimeout(toastTimer2);
    toastTimer2 = setTimeout(function () { toast.hidden = true; }, 3200);
  }

  // The app says that something asked for is done.
  window.__skanproDone = function (what) {
    if (what === 'cleared' || what === 'clear-failed') {
      var go = document.getElementById('clear-go');
      if (go) { go.disabled = false; go.textContent = t('settings.privacy.clear.button'); }
      say(t(what === 'cleared' ? 'settings.privacy.cleared' : 'settings.privacy.clear_failed'));
    } else if (what === 'missing') {
      say(t('downloads.missing'));
    }
  };

  // A moment as a person would say it: the day alone, or (with the time)
  // just the time for today and the day with it before that.
  function when(seconds, withTime) {
    var date = new Date(seconds * 1000);
    var today = date.toDateString() === new Date().toDateString();
    var style = !withTime ? { dateStyle: 'medium' }
      : today ? { timeStyle: 'short' }
      : { day: 'numeric', month: 'short', hour: 'numeric', minute: '2-digit' };
    try { return new Intl.DateTimeFormat(state.lang, style).format(date); } catch (e) { return date.toLocaleString(); }
  }

  // The part of the settings that belongs to Shield: what it has blocked,
  // the groups of filter lists, the sites it is paused on, and its log.
  function renderShield() {
    var shield = state.shield;
    var on = !!state.settings.shield.enabled;
    document.querySelectorAll('[data-shield-on]').forEach(function (el) {
      el.hidden = !on || (!!el.dataset.needs && !state.features[el.dataset.needs]);
    });

    var blocked = state.blocked || 0;
    document.getElementById('shield-count').textContent = blocked > 0 && shield.since > 0
      ? t('settings.shield.count', { n: new Intl.NumberFormat(state.lang).format(blocked), date: when(shield.since, false) })
      : '';

    shield.groups.forEach(function (group) {
      var input = document.querySelector('[data-group="' + group.id + '"]');
      if (input) input.checked = !!group.on;
    });
    document.getElementById('shield-checked').textContent =
      shield.checked > 0 ? t('settings.shield.checked', { when: when(shield.checked, true) }) : t('settings.shield.never_checked');
    var update = document.getElementById('shield-update');
    update.disabled = false;
    update.textContent = t('settings.shield.update');

    var paused = document.getElementById('shield-paused-list');
    paused.textContent = '';
    shield.paused.forEach(function (site) {
      var item = document.createElement('li');
      var name = document.createElement('span');
      name.textContent = site;
      var button = document.createElement('button');
      button.type = 'button';
      button.className = 'btn small';
      button.textContent = t('settings.shield.resume');
      button.addEventListener('click', function () { post({ t: 'shield.resume', host: site }); });
      item.append(name, button);
      paused.append(item);
    });
    document.getElementById('shield-paused').hidden = !on || shield.paused.length === 0;

    var log = document.getElementById('shield-log');
    log.textContent = '';
    shield.log.forEach(function (entry) {
      var item = document.createElement('li');
      var at = document.createElement('time');
      at.textContent = when(entry.at, true);
      var what = document.createElement('span');
      var kind = t('shield.log.' + entry.kind);
      what.textContent = (kind === 'shield.log.' + entry.kind ? entry.kind : kind) + (entry.host ? ' (' + entry.host + ')' : '');
      var detail = document.createElement('span');
      detail.className = 'detail';
      detail.textContent = entry.detail;
      item.append(at, what, detail);
      log.append(item);
    });
    if (shield.log.length === 0) {
      var none = document.createElement('li');
      none.className = 'none';
      none.textContent = t('settings.shield.log.empty');
      log.append(none);
    }
    document.getElementById('shield-log-clear').hidden = shield.log.length === 0;
    document.getElementById('shield-log-row').hidden = !state.settings.shield.diagnostics && shield.log.length === 0;
  }

  // Updates (D-078): what the updater said last, and the one button that
  // looks now, or, once a new version is ready, puts it in place.
  var UPDATE_WORDS = {
    idle: 'settings.update.idle', looking: 'settings.update.looking', latest: 'settings.update.latest',
    fetching: 'settings.update.fetching', ready: 'settings.update.ready', failed: 'settings.update.failed'
  };
  function renderUpdate() {
    var u = state.update;
    if (!u) return;
    var button = document.getElementById('update-look');
    var ready = u.on && u.state === 'ready';
    document.getElementById('update-state').textContent = u.on ? t(UPDATE_WORDS[u.state] || UPDATE_WORDS.idle, { v: u.version, pct: u.pct }) : t('settings.update.off');
    button.hidden = !u.on;
    button.disabled = u.state === 'looking' || u.state === 'fetching';
    button.textContent = t(ready ? 'settings.update.apply' : 'settings.update.look');
    button.classList.toggle('primary', ready);
    button.dataset.ready = ready ? '1' : '';
  }
  window.__skanproUpdate = function (u) {
    if (!state) return;
    state.update = u;
    renderUpdate();
  };

  function bindSettings() {
    document.getElementById('update-look').addEventListener('click', function (e) {
      var ready = e.target.dataset.ready === '1';
      e.target.disabled = true;
      post({ t: ready ? 'update.apply' : 'update.look' });
    });
    document.getElementById('shield-update').addEventListener('click', function (e) {
      // Until the app answers by booting the page again.
      e.target.disabled = true;
      e.target.textContent = t('settings.shield.updating');
      post({ t: 'shield.update' });
    });
    document.getElementById('shield-log-clear').addEventListener('click', function () { post({ t: 'shield.log.clear' }); });
    document.getElementById('clear-go').addEventListener('click', function (e) {
      var kinds = {};
      document.querySelectorAll('[data-clear]').forEach(function (box) { kinds[box.dataset.clear] = box.checked; });
      if (!kinds.history && !kinds.cookies && !kinds.cache && !kinds.downloads) return;
      e.currentTarget.disabled = true;
      e.currentTarget.textContent = t('settings.privacy.clearing');
      post({ t: 'privacy.clear', kinds: kinds, since: Number(document.getElementById('clear-range').value) });
    });
    document.getElementById('downloads-change').addEventListener('click', function () { post({ t: 'downloads.pick' }); });
    document.getElementById('wallpaper-choose').addEventListener('click', chooseWallpaper);
    document.getElementById('store-theme-remove').addEventListener('click', function () { post({ t: 'settings.set', key: 'store_theme', value: null }); });
    document.getElementById('store-theme-find').addEventListener('click', function () { post({ t: 'ext.themes' }); });
    document.getElementById('wallpaper-file').addEventListener('change', function (e) {
      takeWallpaperFile(e.target.files && e.target.files[0]);
      e.target.value = '';
    });
    bindSide();
    bindDots();
    bindFind();
    bindMenus();
    bindPreview();
    document.addEventListener('change', function (e) {
      var el = e.target;
      if (el.dataset.group) {
        post({ t: 'shield.group', id: el.dataset.group, on: el.checked });
        return;
      }
      if (el.id === 'wallpaper-file') return;
      var holder = el.closest('[data-setting]');
      if (!holder) return;
      var value;
      if (el.type === 'checkbox') value = el.checked;
      else if (el.type === 'radio') value = el.value;
      else value = el.dataset.number !== undefined ? Number(el.value) : el.value;
      // "Your picture" with none chosen yet asks for one first; the choice
      // stays where it was until there is one.
      if (holder.dataset.setting === 'wallpaper' && value === 'own' && !state.wallpaper_own) {
        holder.querySelectorAll('input').forEach(function (input) { input.checked = input.value === state.settings.wallpaper; });
        placeThumb(holder);
        chooseWallpaper();
        return;
      }
      if (el.type === 'radio') {
        var seg = el.closest('.seg');
        if (seg) placeThumb(seg);
      }
      post({ t: 'settings.set', key: holder.dataset.setting, value: value });
    });
  }

  // ----- the search box (D-130) -----
  // A real field: what is typed stays here, and the app answers with the
  // rows the address bar would show (window.__skanproSuggest). Enter, or a
  // row, goes in this tab; arrow keys walk the rows, Esc closes them.
  var rowsFor = null, rowsShown = [], picked = -1, own = '';
  var GLYPHS = {
    search: '<circle cx="7" cy="7" r="4.6"/><path d="M10.4 10.4l3.4 3.4"/>',
    page: '<circle cx="8" cy="8" r="6"/><path d="M2 8h12M8 2c2 2.2 2 9.8 0 12M8 2c-2 2.2-2 9.8 0 12"/>'
  };
  function glyph(kind) {
    var svg = document.createElementNS(SVG, 'svg');
    svg.setAttribute('viewBox', '0 0 16 16');
    svg.setAttribute('aria-hidden', 'true');
    svg.innerHTML = GLYPHS[kind] || GLYPHS.page;
    return svg;
  }
  function bindSearch() {
    var box = document.getElementById('search');
    var q = document.getElementById('q');
    var list = document.getElementById('rows');
    var clear = document.getElementById('q-clear');
    function shut() {
      list.hidden = true;
      list.textContent = '';
      rowsShown = [];
      picked = -1;
      q.setAttribute('aria-expanded', 'false');
      q.removeAttribute('aria-activedescendant');
    }
    function changed() {
      own = q.value;
      picked = -1;
      clear.hidden = !own;
      if (eyes) eyes.reading(q);
      if (!own.trim()) { rowsFor = null; shut(); return; }
      post({ t: 'newtab.query', q: own });
    }
    function mark() {
      list.querySelectorAll('.hit').forEach(function (li, i) { li.setAttribute('aria-selected', i === picked ? 'true' : 'false'); });
      if (picked >= 0) {
        var row = rowsShown[picked];
        q.value = row.kind === 'page' ? (row.detail || row.main) : row.main;
        q.setAttribute('aria-activedescendant', 'row-' + picked);
        var r = list.children[picked].getBoundingClientRect();
        if (eyes) eyes.lookAt(r.left + 40, r.top + r.height / 2);
      } else {
        q.value = own;
        q.removeAttribute('aria-activedescendant');
      }
    }
    function go(i) {
      if (i >= 0 && rowsFor !== null && rowsShown[i]) post({ t: 'newtab.pick', q: rowsFor, i: i });
      else if (q.value.trim()) post({ t: 'newtab.go', q: q.value });
      else return;
      if (eyes) eyes.happy();
      shut();
    }
    window.__skanproSuggest = function (data) {
      if (document.activeElement !== q || data.q !== own) return;
      rowsFor = data.q;
      rowsShown = data.rows || [];
      picked = -1;
      list.textContent = '';
      rowsShown.forEach(function (row, i) {
        var li = document.createElement('li');
        li.className = 'hit';
        li.id = 'row-' + i;
        li.setAttribute('role', 'option');
        li.setAttribute('aria-selected', 'false');
        var icon = document.createElement('span');
        icon.className = 'icon';
        if (row.icon) {
          var img = document.createElement('img');
          img.alt = '';
          img.src = row.icon;
          img.addEventListener('error', function () { img.replaceWith(glyph(row.kind)); });
          icon.append(img);
        } else {
          icon.append(glyph(row.kind));
        }
        var main = document.createElement('span');
        main.className = 'main';
        main.textContent = row.main;
        var detail = document.createElement('span');
        detail.className = 'detail';
        detail.textContent = row.detail || '';
        li.append(icon, main, detail);
        // The field keeps the caret while a row is pressed.
        li.addEventListener('pointerdown', function (e) { e.preventDefault(); });
        li.addEventListener('click', function () { go(i); });
        list.append(li);
      });
      list.hidden = rowsShown.length === 0;
      q.setAttribute('aria-expanded', rowsShown.length ? 'true' : 'false');
    };
    q.addEventListener('input', changed);
    q.addEventListener('focus', function () { box.classList.add('focused'); if (eyes) eyes.reading(q); });
    q.addEventListener('blur', function () { box.classList.remove('focused'); shut(); });
    q.addEventListener('keydown', function (e) {
      if (e.isComposing || e.keyCode === 229) return;
      var n = rowsShown.length;
      if ((e.key === 'ArrowDown' || e.key === 'ArrowUp') && n) {
        e.preventDefault();
        if (e.key === 'ArrowDown') picked = picked + 1 >= n ? -1 : picked + 1;
        else picked = picked <= -1 ? n - 1 : picked - 1;
        mark();
      } else if (e.key === 'Enter') {
        e.preventDefault();
        go(picked);
      } else if (e.key === 'Escape') {
        if (n) { e.preventDefault(); picked = -1; mark(); shut(); }
        else if (q.value) { e.preventDefault(); q.value = ''; changed(); }
      }
    });
    q.addEventListener('keyup', function (e) {
      if (eyes && /^(ArrowLeft|ArrowRight|Home|End)$/.test(e.key)) eyes.reading(q);
    });
    clear.addEventListener('pointerdown', function (e) { e.preventDefault(); });
    clear.addEventListener('click', function (e) {
      e.preventDefault();
      q.value = '';
      changed();
      q.focus();
    });
    // The window hands the page the keyboard when a new tab opens, with
    // whatever was typed into the address bar while the page was on its
    // way; a page already there says it is ready.
    // What was typed there goes after what the box held when the tab came
    // to the front, and before any key that reached the page first.
    var held = null;
    window.__skanproTake = function (text) {
      var now = q.value, base = held === null ? '' : held;
      held = null;
      q.focus({ preventScroll: true });
      if (text) {
        q.value = base + text + (now.indexOf(base) === 0 ? now.slice(base.length) : '');
        q.setSelectionRange(q.value.length, q.value.length);
        changed();
      }
    };
    window.__skanproWake = function () { held = q.value; post({ t: 'newtab.ready' }); };
  }

  function bindNewTab() {
    document.getElementById('toast-undo').addEventListener('click', function () {
      if (undoSite) post({ t: 'newtab.show', site: undoSite });
      undoSite = null;
      clearTimeout(toastTimer);
      document.getElementById('toast').hidden = true;
      if (eyes) eyes.happy();
    });
    bindEyes();
    bindSearch();
    // A key pressed anywhere on the page is for the search box: it takes
    // the caret before the key lands, so the letter is typed there.
    addEventListener('keydown', function (e) {
      if (e.ctrlKey || e.metaKey || e.altKey || e.isComposing) return;
      var q = document.getElementById('q'), el = document.activeElement;
      if (el === q) return;
      var pressable = el && /^(BUTTON|A|INPUT|SELECT|TEXTAREA)$/.test(el.nodeName);
      if ((e.key.length === 1 && !(e.key === ' ' && pressable)) || e.key === 'Backspace') {
        // (After what it holds.)
        q.focus({ preventScroll: true });
        q.setSelectionRange(q.value.length, q.value.length);
      }
    }, true);
    var perchTimer = 0;
    addEventListener('resize', function () {
      if (!perchedOn) return;
      clearTimeout(perchTimer);
      perchTimer = setTimeout(function () { if (perchedOn) placeMascot(perchedOn); }, 200);
    });
  }

  // ---------- The installer and the remover (D-078) ----------
  // One window, three faces: where to install, installed, remove. The app
  // knows the drives and what each one would hold SKANPro in.
  var setupFolder = '';
  function gb(bytes) {
    return new Intl.NumberFormat(state.lang, { maximumFractionDigits: bytes < 10 * 1073741824 ? 1 : 0 }).format(bytes / 1073741824) + ' GB';
  }
  function driveOf(folder) {
    var m = /^([A-Za-z]):/.exec(folder || '');
    return m ? m[1].toUpperCase() : null;
  }
  function showFolder() {
    document.getElementById('folder').textContent = setupFolder;
    var box = document.getElementById('drives');
    var current = driveOf(setupFolder);
    box.querySelectorAll('.drive').forEach(function (b) { b.setAttribute('aria-checked', b.dataset.letter === current ? 'true' : 'false'); });
  }
  function renderDrives() {
    var s = state.setup;
    var box = document.getElementById('drives');
    box.hidden = s.drives.length === 0;
    box.textContent = '';
    s.drives.forEach(function (d) {
      var b = document.createElement('button');
      b.type = 'button';
      b.className = 'drive';
      b.dataset.letter = d.letter;
      b.setAttribute('role', 'radio');
      var tight = d.free < 300 * 1048576;
      b.disabled = tight;
      var name = document.createElement('span');
      name.className = 'drive-name';
      name.textContent = d.letter + ':';
      var label = document.createElement('span');
      label.className = 'drive-label';
      label.textContent = d.label || t(d.system ? 'setup.drive.system' : d.removable ? 'setup.drive.removable' : 'setup.drive.local');
      var meter = document.createElement('span');
      meter.className = 'meter';
      var used = document.createElement('i');
      used.style.width = (d.total > 0 ? Math.round(100 * (d.total - d.free) / d.total) : 0) + '%';
      meter.append(used);
      var free = document.createElement('span');
      free.className = 'drive-free';
      free.textContent = tight ? t('setup.drive.full') : t('setup.drive.free', { n: gb(d.free) });
      b.append(name, label, meter, free);
      b.addEventListener('click', function () {
        setupFolder = s.suggest[d.letter];
        showFolder();
      });
      box.append(b);
    });
  }
  // Where the buttons are, for the Windows checks that press them as a
  // person would (tools/ci/smoke-windows.ps1). The app writes it into its
  // trace when it keeps one, and nowhere else.
  function reportSetup() {
    var parts = {};
    ['go', 'pick', 'desktop', 'open', 'close', 'remove', 'remove-data', 'cancel'].forEach(function (id) {
      var el = document.getElementById(id);
      if (!el || !el.offsetParent) return;
      var r = el.getBoundingClientRect();
      parts[id] = [Math.round(r.left), Math.round(r.top), Math.round(r.width), Math.round(r.height)];
    });
    post({ t: 'setup.parts', parts: parts });
  }
  render.setup = function () {
    var s = state.setup;
    if (!s) return;
    // Once laid out, and once any entrance has settled.
    requestAnimationFrame(reportSetup);
    setTimeout(reportSetup, 900);
    var installing = s.mode === 'install';
    var title = t(installing ? 'setup.title' : 'uninstall.title');
    document.title = title;
    document.getElementById('setup-heading').textContent = title;
    document.getElementById('setup-version').textContent = t('settings.about.version', { v: state.version });
    document.getElementById('install').hidden = !installing || !!s.done;
    document.getElementById('done').hidden = !s.done;
    document.getElementById('uninstall').hidden = installing;
    if (!installing) return;
    if (!setupFolder) setupFolder = s.folder;
    document.getElementById('done-folder').textContent = s.done || '';
    renderDrives();
    showFolder();
    document.getElementById('pick').hidden = !s.pick;
    var again = document.getElementById('again');
    again.hidden = !s.installed;
    again.textContent = s.installed ? t('setup.again', { folder: s.installed }) : '';
  };
  function bindSetup() {
    document.getElementById('pick').addEventListener('click', function () { post({ t: 'setup.pick', folder: setupFolder }); });
    document.getElementById('go').addEventListener('click', function (e) {
      e.target.disabled = true;
      e.target.textContent = t('setup.working');
      document.getElementById('install-failed').hidden = true;
      post({ t: 'setup.install', folder: setupFolder, desktop: document.getElementById('desktop').checked });
    });
    document.getElementById('open').addEventListener('click', function () { post({ t: 'setup.open' }); });
    document.getElementById('close').addEventListener('click', function () { post({ t: 'setup.close' }); });
    document.getElementById('cancel').addEventListener('click', function () { post({ t: 'setup.close' }); });
    document.getElementById('remove').addEventListener('click', function (e) {
      e.target.disabled = true;
      e.target.textContent = t('uninstall.working');
      document.getElementById('uninstall-failed').hidden = true;
      post({ t: 'uninstall.go', remove_data: document.getElementById('remove-data').checked });
    });
    window.__setupFolder = function (folder) {
      setupFolder = folder;
      showFolder();
    };
    window.__setupDone = function (said) {
      var installing = state.setup.mode === 'install';
      if (said.ok) {
        state.setup.done = said.folder;
        render.setup();
        document.getElementById('open').focus();
        return;
      }
      var box = document.getElementById(installing ? 'install-failed' : 'uninstall-failed');
      box.textContent = t('setup.failed.' + said.why) + (said.detail ? ' (' + said.detail + ')' : '');
      box.hidden = false;
      var button = document.getElementById(installing ? 'go' : 'remove');
      button.disabled = false;
      button.textContent = t(installing ? 'setup.install' : 'uninstall.go');
    };
  }

  // The extensions page (D-079): a card per extension, with its switch,
  // what it may do, a newer version that waits for a yes, and the ways to
  // its settings, its page in the store and its removal. Built again from
  // the app's data each time; a card that is going keeps its place until
  // it has slid away.
  var removing = {};
  function extCard(item) {
    var card = document.createElement('article');
    card.className = 'ext';
    card.dataset.id = item.id;
    if (item.source) card.dataset.source = item.source;
    card.classList.toggle('off', !item.enabled);
    var head = document.createElement('div');
    head.className = 'ext-head';
    var tile = document.createElement('span');
    tile.className = 'ext-icon';
    if (item.icon) {
      var img = document.createElement('img');
      img.alt = '';
      img.src = item.icon;
      tile.append(img);
    } else {
      tile.textContent = (item.name.match(/[\p{L}\p{N}]/u) || ['?'])[0].toUpperCase();
    }
    var text = document.createElement('div');
    text.className = 'ext-text';
    var name = document.createElement('span');
    name.className = 'ext-name';
    name.textContent = item.name;
    var version = document.createElement('span');
    version.className = 'ext-version';
    version.textContent = item.version;
    name.append(' ', version);
    // One of the person's own (D-180) says so: it has no store behind it.
    if (item.store === 'own') {
      var badge = document.createElement('span');
      badge.className = 'ext-badge';
      badge.textContent = t('ext.own.badge');
      name.append(badge);
    }
    var about = document.createElement('span');
    about.className = 'ext-about';
    about.textContent = item.description;
    text.append(name, about);
    var toggle = document.createElement('input');
    toggle.type = 'checkbox';
    toggle.className = 'switch';
    toggle.setAttribute('role', 'switch');
    toggle.checked = item.enabled;
    toggle.setAttribute('aria-label', t(item.enabled ? 'ext.turn_off' : 'ext.turn_on', { name: item.name }));
    toggle.addEventListener('change', function () {
      card.classList.toggle('off', !toggle.checked);
      post({ t: 'ext.enable', id: item.id, on: toggle.checked });
    });
    head.append(tile, text, toggle);
    card.append(head);
    if (developer) card.append(extDevInfo(item));

    if (item.waiting) {
      var wait = document.createElement('div');
      wait.className = 'ext-wait';
      var words = document.createElement('span');
      words.textContent = t('ext.waiting', { version: item.waiting.version }) + (item.waiting.perms.length ? ' ' + item.waiting.perms.join('; ') + '.' : '');
      var accept = document.createElement('button');
      accept.type = 'button';
      accept.className = 'btn small primary';
      accept.textContent = t('ext.accept');
      accept.addEventListener('click', function () {
        accept.disabled = true;
        post({ t: 'ext.accept', id: item.id });
      });
      wait.append(words, accept);
      card.append(wait);
    }

    var perms = document.createElement('details');
    perms.className = 'ext-perms';
    var summary = document.createElement('summary');
    summary.textContent = item.perms.length ? t('ext.perms', { n: item.perms.length }) : t('ext.perms.none');
    perms.append(summary);
    if (item.perms.length) {
      var list = document.createElement('ul');
      item.perms.forEach(function (perm) {
        var li = document.createElement('li');
        li.textContent = perm;
        list.append(li);
      });
      perms.append(list);
    } else {
      perms.classList.add('none');
    }

    // What it may do on the left, the ways out on the right: the list opens
    // downwards and the buttons stay where they are.
    var foot = document.createElement('div');
    foot.className = 'ext-foot';
    var actions = document.createElement('div');
    actions.className = 'ext-actions';
    if (item.options) {
      var options = document.createElement('button');
      options.type = 'button';
      options.className = 'btn small ext-options';
      options.textContent = t('ext.options');
      options.disabled = !item.enabled;
      options.addEventListener('click', function () { post({ t: 'ext.options', id: item.id }); });
      actions.append(options);
    }
    if (item.page) {
      var store = document.createElement('a');
      store.className = 'quiet-link';
      store.href = item.page;
      store.target = '_blank';
      store.textContent = t('ext.in_store.' + item.store);
      actions.append(store);
    }
    // One of the person's own is copied again from where it came from.
    if (item.store === 'own' && item.source) {
      var reload = document.createElement('button');
      reload.type = 'button';
      reload.className = 'btn small ext-reload';
      reload.setAttribute('aria-label', t('ext.own.reload.label', { name: item.name }));
      reload.innerHTML = '<svg viewBox="0 0 20 20" aria-hidden="true"><path d="M15.5 10a5.5 5.5 0 1 1-1.6-3.9M14.4 3.6v3h-3"/></svg>';
      var words = document.createElement('span');
      words.textContent = t('ext.own.reload');
      reload.append(words);
      reload.addEventListener('animationend', function () { reload.classList.remove('turn'); });
      reload.addEventListener('click', function () {
        if (reload.classList.contains('busy')) return;
        reload.classList.remove('turn');
        void reload.offsetWidth;
        reload.classList.add('turn');
        post({ t: 'ext.own.reload', id: item.id });
      });
      actions.append(reload);
    }
    // Removing asks twice: the first press says what the second does.
    var remove = document.createElement('button');
    remove.type = 'button';
    remove.className = 'btn small quiet danger';
    remove.textContent = t('ext.remove');
    var armed = 0;
    remove.addEventListener('click', function () {
      if (!armed) {
        remove.textContent = t('ext.remove.sure');
        remove.classList.add('armed');
        armed = setTimeout(function () {
          armed = 0;
          remove.textContent = t('ext.remove');
          remove.classList.remove('armed');
        }, 3500);
        return;
      }
      clearTimeout(armed);
      removing[item.id] = Date.now();
      card.classList.add('leaving');
      setTimeout(function () {
        post({ t: 'ext.remove', id: item.id });
        card.remove();
        if (!document.querySelector('#ext-list .ext')) showExtEmpty(true);
        say(t('ext.removed', { name: item.name }));
      }, reduced() ? 0 : 200);
    });
    actions.append(remove);
    foot.append(perms, actions);
    card.append(foot);
    if (item.partly) {
      var partly = document.createElement('p');
      partly.className = 'ext-partly';
      partly.textContent = t('ext.ask.partly');
      card.append(partly);
    }
    return card;
  }

  // Developer mode's line on a card: the id (a press copies it) and, for
  // one of the person's own, where it was loaded from (a press shows it in
  // its folder).
  var developer = false;
  function extChip(label, value, title) {
    var chip = document.createElement('button');
    chip.type = 'button';
    chip.className = 'ext-chip';
    chip.title = title;
    var b = document.createElement('b');
    b.textContent = label;
    var v = document.createElement('span');
    v.textContent = value;
    chip.append(b, v);
    return chip;
  }

  function copyText(text) {
    if (navigator.clipboard && navigator.clipboard.writeText) {
      return navigator.clipboard.writeText(text).catch(function () { return copyByHand(text); });
    }
    return Promise.resolve(copyByHand(text));
  }

  function copyByHand(text) {
    var area = document.createElement('textarea');
    area.value = text;
    area.style.position = 'fixed';
    area.style.opacity = '0';
    document.body.append(area);
    area.select();
    try { document.execCommand('copy'); } catch (e) { /* nothing more to try */ }
    area.remove();
  }

  function extDevInfo(item) {
    var line = document.createElement('div');
    line.className = 'ext-dev-info';
    var id = extChip(t('ext.id'), item.id, t('ext.id.copy'));
    id.classList.add('ext-id');
    id.addEventListener('click', function () {
      copyText(item.id).then(function () {
        id.classList.add('done');
        setTimeout(function () { id.classList.remove('done'); }, 1200);
        say(t('ext.id.copied'));
      });
    });
    line.append(id);
    if (item.store === 'own' && item.source) {
      var from = extChip(t('ext.own.from'), item.source, t('ext.own.show'));
      from.classList.add('ext-source');
      from.addEventListener('click', function () { post({ t: 'ext.own.show', id: item.id }); });
      line.append(from);
    }
    return line;
  }

  // The developer bar: open while developer mode is on; busy while a copy
  // is being made; what went wrong, with a second try.
  var ownSeen = null;
  function renderOwn(data) {
    var own = data.own || { busy: null, failed: null, done: 0 };
    var group = document.getElementById('ext-dev-group');
    var dev = document.getElementById('ext-dev');
    dev.checked = !!data.developer;
    group.classList.toggle('on', !!data.developer);
    document.getElementById('ext-dev-bar').inert = !data.developer;
    var busy = !!own.busy;
    document.getElementById('ext-own-busy').hidden = !busy;
    document.getElementById('ext-own-folder').disabled = busy;
    document.getElementById('ext-own-file').disabled = busy;
    var failed = document.getElementById('ext-own-failed');
    var wasHidden = failed.hidden;
    failed.hidden = !own.failed;
    if (own.failed) {
      document.getElementById('ext-own-failed-title').textContent = t('ext.own.failed', { name: own.failed.name || own.failed.source });
      document.getElementById('ext-own-failed-why').textContent = own.failed.why;
      // The engine's and the reader's own words, for the one who wrote it.
      document.getElementById('ext-own-failed-detail').textContent = own.failed.why === own.failed.detail ? '' : own.failed.detail;
      document.getElementById('ext-own-retry').disabled = busy;
      if (wasHidden) {
        failed.style.animation = 'none';
        void failed.offsetWidth;
        failed.style.animation = '';
      }
    }
    document.querySelectorAll('#ext-list .ext').forEach(function (card) {
      var reload = card.querySelector('.ext-reload');
      if (reload) reload.classList.toggle('busy', busy && own.busy === card.dataset.source);
    });
    if (ownSeen !== null && own.done > ownSeen && own.last) {
      say(t(own.again ? 'ext.own.reloaded' : 'ext.own.added', { name: own.last }));
      var landed = own.id && document.querySelector('#ext-list .ext[data-id="' + CSS.escape(own.id) + '"]');
      if (landed) ownLanded(landed);
    }
    ownSeen = own.done;
  }

  // The card of one just loaded comes into sight (a new one is last in
  // the list, often below the fold) and lights up once, a ring that
  // springs out from it.
  function ownLanded(card) {
    var box = card.getBoundingClientRect();
    if (box.top < 0 || box.bottom > innerHeight) card.scrollIntoView({ behavior: reduced() ? 'auto' : 'smooth', block: 'center' });
    card.classList.remove('landed');
    void card.offsetWidth;
    card.classList.add('landed');
  }

  function showExtEmpty(on) {
    document.getElementById('ext-empty').hidden = !on;
    document.getElementById('ext-lede').hidden = on;
  }

  // A card is kept while what it shows is the same, so a switch that was
  // just pressed finishes its slide and the keyboard stays where it was;
  // only the on/off state is set in place. A card that is new while the
  // page is open arrives with a little hop.
  var extCards = {};
  var extSeen = null;
  function extOn(card, item) {
    card.classList.toggle('off', !item.enabled);
    var toggle = card.querySelector('.switch');
    toggle.checked = item.enabled;
    toggle.setAttribute('aria-label', t(item.enabled ? 'ext.turn_off' : 'ext.turn_on', { name: item.name }));
    var options = card.querySelector('.ext-options');
    if (options) options.disabled = !item.enabled;
  }

  render.extensions = function () {
    var data = state.extensions || { on: false, items: [] };
    developer = !!data.developer;
    document.querySelectorAll('[data-needs-ext]').forEach(function (el) { el.hidden = !data.on; });
    var off = document.getElementById('ext-off');
    off.hidden = data.on;
    off.textContent = data.on ? '' : t(state.incognito ? 'ext.off.incognito' : 'ext.off.system');
    var look = document.getElementById('ext-look');
    look.disabled = !!data.looking;
    document.getElementById('ext-look-text').textContent = t(data.looking ? 'ext.looking' : 'ext.look');
    var list = document.getElementById('ext-list');
    // A card being removed stays away, unless the app still lists it a
    // few seconds later: then removing failed and it comes back.
    var now = Date.now();
    var items = data.items.filter(function (item) { return !(removing[item.id] && now - removing[item.id] < 4000); });
    var next = {};
    items.forEach(function (item, i) {
      var key = JSON.stringify(Object.assign({}, item, { enabled: null })) + (developer ? ' dev' : '');
      var had = extCards[item.id];
      var card;
      if (had && had.key === key && had.card.isConnected) {
        card = had.card;
        extOn(card, item);
      } else {
        card = extCard(item);
        if (had && had.card.isConnected) {
          card.querySelector('.ext-perms').open = had.card.querySelector('.ext-perms').open;
          had.card.replaceWith(card);
        } else if (extSeen && !extSeen[item.id]) {
          card.classList.add('arriving');
        }
      }
      next[item.id] = { card: card, key: key };
      if (list.children[i] !== card) list.insertBefore(card, list.children[i] || null);
    });
    Object.keys(extCards).forEach(function (id) {
      if (!next[id]) extCards[id].card.remove();
    });
    extCards = next;
    extSeen = {};
    items.forEach(function (item) { extSeen[item.id] = true; delete removing[item.id]; });
    showExtEmpty(data.on && !items.length);
    // Nothing installed, nothing to look for.
    look.hidden = !data.on || !items.length;
    if (!data.on) document.getElementById('ext-lede').hidden = true;
    renderOwn(data);
    renderDots();
    if (bubbleFor) showBubble(bubbleFor, bubblePinned, true);
  };

  function bindExtensions() {
    bindDots();
    var dev = document.getElementById('ext-dev');
    dev.addEventListener('change', function () {
      // At once, before the app answers: the bar opens under the finger.
      document.getElementById('ext-dev-group').classList.toggle('on', dev.checked);
      document.getElementById('ext-dev-bar').inert = !dev.checked;
      post({ t: 'settings.set', key: 'ext_developer', value: dev.checked });
    });
    document.getElementById('ext-own-folder').addEventListener('click', function () { post({ t: 'ext.own.folder' }); });
    document.getElementById('ext-own-file').addEventListener('click', function () { post({ t: 'ext.own.file' }); });
    document.getElementById('ext-own-retry').addEventListener('click', function () {
      document.getElementById('ext-own-retry').disabled = true;
      post({ t: 'ext.own.retry' });
    });
    document.getElementById('ext-own-dismiss').addEventListener('click', function () {
      document.getElementById('ext-own-failed').hidden = true;
      post({ t: 'ext.own.dismiss' });
    });
    var store = function () { post({ t: 'ext.store' }); };
    document.getElementById('ext-store').addEventListener('click', store);
    document.getElementById('ext-empty-store').addEventListener('click', store);
    document.getElementById('ext-look').addEventListener('click', function () {
      var look = document.getElementById('ext-look');
      look.disabled = true;
      document.getElementById('ext-look-text').textContent = t('ext.looking');
      post({ t: 'ext.look' });
    });
  }

  // An address that names a part of the page (settings#shield) shows that
  // part: once, when the page has been filled in and has its real height.
  var shown = false;
  function showPart() {
    var part = location.hash.length > 1 ? document.getElementById(location.hash.slice(1)) : null;
    if (part) part.scrollIntoView();
  }

  window.__skanproBoot = function (data) {
    state = data;
    applyTheme();
    applyStrings();
    // Parts with nothing behind them on this system stay hidden.
    document.querySelectorAll('[data-needs]').forEach(function (el) { el.hidden = !state.features[el.dataset.needs]; });
    if (render[page]) render[page]();
    // A page with a script of its own (passwords.js) draws itself.
    else if (typeof window.__skanproRender === 'function') window.__skanproRender(state, t, post);
    root.dataset.ready = '1';
    if (!shown) { shown = true; showPart(); }
  };

  // The task manager: the app measures, the page asks again every two
  // seconds while it is in sight.
  if (page === 'tasks') {
    var mb = function (bytes) {
      return new Intl.NumberFormat(state ? state.lang : 'vi', { maximumFractionDigits: bytes < 100 * 1048576 ? 1 : 0 }).format(bytes / 1048576) + ' MB';
    };
    var one = function (n) {
      return new Intl.NumberFormat(state ? state.lang : 'vi', { minimumFractionDigits: 1, maximumFractionDigits: 1 }).format(n);
    };
    window.__skanproTasks = function (data) {
      if (!state) return;
      document.getElementById('tasks-memory').textContent = data.measured ? t('tasks.total_memory', { n: mb(data.memory) }) : '';
      document.getElementById('tasks-cpu').textContent = data.measured ? t('tasks.total_cpu', { n: one(data.cpu) }) : '';
      document.getElementById('tasks-none').hidden = data.measured;
      document.getElementById('tasks-box').hidden = !data.measured;
      var body = document.querySelector('#tasks tbody');
      body.textContent = '';
      data.rows.forEach(function (row) {
        var tr = document.createElement('tr');
        if (row.cpu != null && row.cpu >= 10) tr.className = 'busy';
        var what = document.createElement('td');
        var cell = document.createElement('span');
        cell.className = 'what';
        var name = document.createElement('span');
        var detail = document.createElement('span');
        detail.className = 'hint';
        if (row.tabs.length) {
          name.textContent = row.tabs.join(', ');
          detail.textContent = t('tasks.kind.' + row.kind);
        } else {
          name.textContent = t('tasks.kind.' + row.kind);
          detail.textContent = t('tasks.about.' + row.kind);
        }
        cell.append(name, detail);
        what.append(cell);
        var memory = document.createElement('td');
        memory.className = 'num';
        memory.textContent = mb(row.memory);
        var cpu = document.createElement('td');
        cpu.className = 'num';
        cpu.textContent = row.cpu == null ? '…' : one(row.cpu) + ' %';
        tr.append(what, memory, cpu);
        body.append(tr);
      });
      document.getElementById('tasks-asleep').textContent = data.asleep.length ? t('tasks.asleep', { n: data.asleep.length }) : '';
    };
    var ask = function () { if (!document.hidden) post({ t: 'tasks.ask' }); };
    setInterval(ask, 2000);
    document.addEventListener('visibilitychange', ask);
    setTimeout(ask, 50);
  }

  if (page === 'settings') bindSettings();
  if (page === 'history') bindHistory();
  if (page === 'downloads') bindDownloads();
  if (page === 'extensions') bindExtensions();
  if (page === 'newtab') bindNewTab();
  if (page === 'setup') bindSetup();
  addEventListener('contextmenu', function (e) { e.preventDefault(); });
  post({ t: 'page.hello', page: page });
  // If the app never answers, show the page rather than nothing.
  setTimeout(function () { root.dataset.ready = '1'; }, 500);
})();
