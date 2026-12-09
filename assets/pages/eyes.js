// The eyes of SKANPro's logo, wherever the logo is on our pages: the new
// tab page (D-132), the settings, the installer (D-151). Each logo is built
// here in layers from the same two pictures: the glasses, and the pupils,
// which look where the pointer is; lids that blink, droop, smile and frown;
// brows, blush and the rest, which only show when they have something to
// say. What a typed word feels is read by the app, in Rust
// (skanpro_core::mascot, D-150); this only draws it.
//
// Light by design: small springs move everything and one shared frame loop
// runs only while something moves; nothing runs while the eyes are still,
// nor while the page is out of sight, and nothing moves at all with less
// motion asked for or lively eyes turned off. A typed face holds a few
// seconds; a sleeping logo stops its "z"s after a while.
(function () {
  'use strict';

  var NS = 'http://www.w3.org/2000/svg';
  // In the logo's own units (1024 x 537): the lenses' insides and where the
  // pupils sit; how far the pupils may go; where the lids are open and shut.
  var LENS = [
    { cx: 270.5, cy: 230.5, rx: 180, ry: 173, px: 271, py: 235.5, side: 'left' },
    { cx: 740.5, cy: 232.5, rx: 182, ry: 175, px: 751, py: 235.5, side: 'right' }
  ];
  var REACH_X = 36, REACH_Y = 26, UP_OPEN = -235, UP_SHUT = 78, LOW_OPEN = 150;
  // A face from a typed word holds this long (ms); some need longer.
  var HOLD = 3200, HOLD_LONG = { cry: 4400, love: 3800, sleepy: 3600, laugh: 2600, wink: 1300, proud: 2600 };
  // Left alone: drowsy, then asleep; asleep, only a press wakes them
  // ("để lâu tầm 5p thì nó sẽ ngủ, quay lại đánh nó mới thức").
  var DROWSY = 180000, ASLEEP = 300000, ZZZ_FOR = 30000;
  // Pressed too often: cross, then angry, then the eye on the side pressed
  // most gets a pirate's patch for a while.
  var CROSS = 6, ANGRY = 9, BLIND = 12, PATCH_FOR = 40000, HURT_EASES = 2500;

  // Effects slow enough to draw at 30 frames a second, which is all they
  // keep the loop running for once nothing else moves.
  var LAZY = { zzz: 1, drool: 1, sweat: 1 };

  var all = [];
  var running = false, lastFrame = 0;
  var lastActive = Date.now();
  var hour = new Date().getHours(), night = hour >= 23 || hour < 5;
  var counter = 0;

  // pages.js says when they must stay still.
  var reduceQuery = matchMedia('(prefers-reduced-motion: reduce)');
  var api = { calm: function () { return reduceQuery.matches; } };
  function calm() { return api.calm(); }

  // ----- the drawing -----

  function heartPath(s) {
    return 'M0 ' + 58 * s + 'C' + -92 * s + ' ' + 2 * s + ' ' + -104 * s + ' ' + -66 * s + ' ' + -52 * s + ' ' + -82 * s +
      'C' + -20 * s + ' ' + -92 * s + ' 0 ' + -64 * s + ' 0 ' + -50 * s + 'C0 ' + -64 * s + ' ' + 20 * s + ' ' + -92 * s + ' ' + 52 * s + ' ' + -82 * s +
      'C' + 104 * s + ' ' + -66 * s + ' ' + 92 * s + ' ' + 2 * s + ' 0 ' + 58 * s + 'Z';
  }
  function starPath(r1, r2) {
    var d = '';
    for (var i = 0; i < 10; i++) {
      var a = -Math.PI / 2 + i * Math.PI / 5, r = i % 2 ? r2 : r1;
      d += (i ? 'L' : 'M') + (Math.cos(a) * r).toFixed(1) + ' ' + (Math.sin(a) * r).toFixed(1);
    }
    return d + 'Z';
  }
  function spiralPath() {
    var d = '';
    for (var i = 0; i <= 64; i++) {
      var a = i / 64 * Math.PI * 5.2, r = 6 + i * 1.32;
      d += (i ? 'L' : 'M') + (Math.cos(a) * r).toFixed(1) + ' ' + (Math.sin(a) * r).toFixed(1);
    }
    return d;
  }
  function sparklePath(r) { return 'M0 ' + -r + 'Q0 0 ' + r + ' 0Q0 0 0 ' + r + 'Q0 0 ' + -r + ' 0Q0 0 0 ' + -r + 'Z'; }
  var DROP = 'M0 -26C10 -10 18 2 18 12A18 18 0 0 1 -18 12C-18 2 -10 -10 0 -26Z';

  // The layers of one logo; `id` keeps its clip paths and gradients apart
  // from those of the other logos on the page.
  function markup(id) {
    var eye = function (L) {
      var s = L.side, x = L.px, y = L.py;
      var upper = s === 'left' ? 'M60 -402H480V234Q270 331 60 234Z' : 'M528 -402H952V236Q740 334 528 236Z';
      var lash = s === 'left' ? 'M60 234Q270 331 480 234' : 'M528 236Q740 334 952 236';
      var lower = s === 'left' ? 'M60 864H480V386Q270 144 60 386Z' : 'M528 868H952V390Q740 145 528 390Z';
      var wince = s === 'left' ? 'M-58 -50L46 0L-58 50' : 'M58 -50L-46 0L58 50';
      return '<g clip-path="url(#lens-' + s + '-' + id + ')">' +
        '<image class="pupil ' + s + '" href="/logo-pupils.webp" width="1024" height="537"/>' +
        '<g class="shape ' + s + '"><g transform="translate(' + x + ' ' + y + ')">' +
          '<g class="s-heart" display="none"><path d="' + heartPath(1.05) + '"/><ellipse class="hl" cx="-40" cy="-44" rx="18" ry="12"/></g>' +
          '<g class="s-star" display="none"><path d="' + starPath(104, 46) + '"/><circle class="hl" cx="-22" cy="-30" r="12"/></g>' +
          '<path class="s-spiral" display="none" d="' + spiralPath() + '"/>' +
          '<path class="s-x" display="none" d="M-62 -62L62 62M62 -62L-62 62"/>' +
        '</g></g>' +
        '<g class="lid upper ' + s + '"><path class="skin" d="' + upper + '" fill="url(#lid-' + id + ')"/><path class="lash" d="' + lash + '"/></g>' +
        '<path class="lid lower ' + s + '" d="' + lower + '" fill="url(#lid-low-' + id + ')"/>' +
        '<path class="wince ' + s + '" d="' + wince + '" transform="translate(' + L.cx + ' ' + (L.cy + 10) + ')" opacity="0"/>' +
      '</g>';
    };
    var tears = '';
    for (var i = 0; i < 4; i++) tears += '<path class="tear" d="' + DROP + '" opacity="0"/>';
    var hearts = '';
    for (i = 0; i < 3; i++) hearts += '<path class="fx-heart" d="' + heartPath(0.42) + '" opacity="0"/>';
    var sparkles = '';
    for (i = 0; i < 4; i++) sparkles += '<path class="fx-sparkle" d="' + sparklePath(34) + '" opacity="0"/>';
    var zs = '';
    for (i = 0; i < 3; i++) zs += '<text class="fx-z" opacity="0">z</text>';
    return '<defs>' +
        '<clipPath id="lens-left-' + id + '"><ellipse cx="270.5" cy="230.5" rx="180" ry="173"/></clipPath>' +
        '<clipPath id="lens-right-' + id + '"><ellipse cx="740.5" cy="232.5" rx="182" ry="175"/></clipPath>' +
        '<linearGradient id="shade-' + id + '" x1="0" y1="0" x2="0.35" y2="1"><stop offset="0" stop-color="#3a3a46" stop-opacity=".9"/><stop offset="1" stop-color="#0c0c12" stop-opacity=".94"/></linearGradient>' +
        '<linearGradient id="lid-' + id + '" x1="0" y1="0" x2="0" y2="1"><stop offset=".55" stop-color="#F7D9DC"/><stop offset="1" stop-color="#EDBFC5"/></linearGradient>' +
        '<linearGradient id="lid-low-' + id + '" x1="0" y1="1" x2="0" y2="0"><stop offset=".55" stop-color="#F9E1E4"/><stop offset="1" stop-color="#EFC3C9"/></linearGradient>' +
      '</defs>' +
      '<image class="lens" href="/logo-lens.webp" width="1024" height="537"/>' +
      '<g class="blush" opacity="0"><ellipse cx="256" cy="492" rx="84" ry="30"/><ellipse cx="736" cy="492" rx="84" ry="30"/>' +
        '<path d="M214 474l-14 32M250 474l-14 32M286 474l-14 32M694 474l-14 32M730 474l-14 32M766 474l-14 32"/></g>' +
      eye(LENS[0]) + eye(LENS[1]) +
      // The glass in front of a lid keeps its shine.
      '<g class="glare"><path d="M150 150 Q190 95 260 82"/><path d="M620 152 Q660 97 730 84"/></g>' +
      '<g class="tears">' + tears + '</g>' +
      '<g class="brows"><path class="brow left" d="M-104 14Q0 -30 104 14" opacity="0"/><path class="brow right" d="M-104 14Q0 -30 104 14" opacity="0"/></g>' +
      // A pirate's patch, drawn for the left eye and turned over for the right.
      '<g class="patch" opacity="0"><g class="patch-in">' +
        '<path class="strap" d="M36 262Q96 176 176 158M352 150Q600 30 1004 18"/>' +
        '<ellipse class="cloth" cx="270" cy="236" rx="128" ry="118"/>' +
        '<path class="stitch" d="M176 180Q270 120 364 180"/>' +
      '</g></g>' +
      // Sunglasses: always in an incognito window, and for anyone who
      // double-clicks the glasses.
      '<g class="shades"><ellipse cx="270.5" cy="230.5" rx="184" ry="177" fill="url(#shade-' + id + ')"/><ellipse cx="740.5" cy="232.5" rx="186" ry="179" fill="url(#shade-' + id + ')"/>' +
        '<path class="glint" d="M150 150 Q190 95 260 82"/><path class="glint" d="M620 152 Q660 97 730 84"/></g>' +
      '<g class="fx">' +
        '<g class="fx-anger" opacity="0" transform="translate(944 0)"><path d="M-46 -14Q-14 -14 -14 -46M14 -46Q14 -14 46 -14M46 14Q14 14 14 46M-14 46Q-14 14 -46 14"/></g>' +
        '<path class="fx-sweat" d="' + DROP + '" opacity="0"/>' +
        '<path class="fx-drool" d="' + DROP + '" opacity="0"/>' +
        '<g class="fx-bang" opacity="0"><path d="M0 -70L0 -8"/><circle cx="0" cy="22" r="11"/></g>' +
        '<g class="fx-what" opacity="0"><path d="M-30 -48Q-30 -80 2 -80Q34 -80 34 -52Q34 -30 4 -20L4 0"/><circle cx="4" cy="26" r="11"/></g>' +
        hearts + sparkles + zs +
      '</g>' +
      '<g class="hat" display="none"></g>';
  }

  // The day's hat, if it is a day for one: Christmas, the new year, Tết.
  // Tết by Vietnam's lunar calendar (UTC+7; in 2030 a day before China's),
  // its first day each year to 2036 (RESEARCH 20.3); the hat is on from the
  // eve to the fourth day.
  var TET = ['2027-02-06', '2028-01-26', '2029-02-13', '2030-02-02', '2031-01-23', '2032-02-11', '2033-01-31', '2034-02-19', '2035-02-08', '2036-01-28'];
  function occasion(now) {
    var m = now.getMonth() + 1, d = now.getDate();
    if (m === 12 && d >= 24 && d <= 26) return 'noel';
    if ((m === 12 && d === 31) || (m === 1 && d === 1)) return 'new_year';
    for (var i = 0; i < TET.length; i++) {
      var p = TET[i].split('-'), first = new Date(Number(p[0]), Number(p[1]) - 1, Number(p[2]));
      var days = Math.round((new Date(now.getFullYear(), now.getMonth(), now.getDate()) - first) / 86400000);
      if (days >= -1 && days <= 3) return 'tet';
    }
    return null;
  }
  var HATS = {
    noel: '<g transform="translate(930 18) rotate(18)"><path class="hat-red" d="M-96 0Q-40 -170 120 -128Q70 -70 96 0Z"/>' +
      '<rect class="hat-white" x="-112" y="-14" width="226" height="44" rx="22"/><circle class="hat-white" cx="122" cy="-128" r="26"/></g>',
    new_year: '<g transform="translate(505 26)"><path class="hat-party" d="M-64 0L0 -170L64 0Z"/><path class="hat-stripe" d="M-42 -56L24 -64M-22 -110L14 -116"/>' +
      '<circle class="hat-pom" cx="0" cy="-172" r="20"/></g>',
    tet: '<g transform="translate(118 44)">' + [0, 1, 2, 3, 4].map(function (i) {
      return '<ellipse class="hat-mai" cx="0" cy="-26" rx="17" ry="27" transform="rotate(' + i * 72 + ')"/>';
    }).join('') + '<circle class="hat-mai-in" r="13"/></g>' +
      '<g transform="translate(70 92) scale(.66)">' + [0, 1, 2, 3, 4].map(function (i) {
        return '<ellipse class="hat-mai" cx="0" cy="-26" rx="17" ry="27" transform="rotate(' + (i * 72 + 30) + ')"/>';
      }).join('') + '<circle class="hat-mai-in" r="13"/></g>'
  };

  // ----- one logo -----

  function spring(v, k, d, eps) { return { v: v, s: 0, t: v, k: k, d: d, eps: eps, rest: v }; }

  function make(svg, opts) {
    opts = opts || {};
    var id = 'e' + (++counter);
    svg.innerHTML = markup(id);
    svg.classList.add('mascot');
    var q = function (sel) { return svg.querySelector(sel); };
    var qa = function (sel) { return [].slice.call(svg.querySelectorAll(sel)); };
    var pupils = [q('.pupil.left'), q('.pupil.right')];
    var shapes = [q('.shape.left'), q('.shape.right')];
    var uppers = [q('.lid.upper.left'), q('.lid.upper.right')], lowers = [q('.lid.lower.left'), q('.lid.lower.right')];
    var winces = [q('.wince.left'), q('.wince.right')];
    var brows = [q('.brow.left'), q('.brow.right')];
    var glare = q('.glare'), shades = q('.shades'), blush = q('.blush'), patchEl = q('.patch'), patchIn = q('.patch-in');
    var tears = qa('.tear'), fxHearts = qa('.fx-heart'), fxSparkles = qa('.fx-sparkle'), fxZ = qa('.fx-z');
    var fxAnger = q('.fx-anger'), fxSweat = q('.fx-sweat'), fxDrool = q('.fx-drool'), fxBang = q('.fx-bang'), fxWhat = q('.fx-what');
    var hat = q('.hat');
    // Small logos (the settings' corner) leave the words-like marks out.
    var tiny = !!opts.tiny;
    // How big it is beside the new tab page's (188 px): hops and pulls
    // go as far for its size.
    function k() { var w = svg.clientWidth || svg.getBoundingClientRect().width; return w ? w / 188 : 1; }

    var S = {
      lx: spring(0, 170, 17, 0.05), ly: spring(0, 170, 17, 0.05), rx: spring(0, 170, 17, 0.05), ry: spring(0, 170, 17, 0.05),
      ls: spring(1, 300, 22, 0.002), rs: spring(1, 300, 22, 0.002),
      lu: spring(0, 900, 38, 0.002), ru: spring(0, 900, 38, 0.002), ll: spring(0, 420, 28, 0.002), rl: spring(0, 420, 28, 0.002),
      tilt: spring(0, 300, 24, 0.02), bo: spring(0, 260, 24, 0.002), bl: spring(0, 300, 22, 0.05), bt: spring(0, 300, 22, 0.02), ba: spring(0, 300, 22, 0.002),
      blush: spring(0, 200, 24, 0.002), shade: spring(0, 220, 20, 0.002), patch: spring(0, 380, 15, 0.002),
      bx: spring(0, 260, 15, 0.05), by: spring(0, 260, 15, 0.05), zoom: spring(1, 240, 19, 0.001),
      sx: spring(1, 520, 14, 0.001), sy: spring(1, 520, 14, 0.001), rot: spring(0, 220, 16, 0.02)
    };
    var names = Object.keys(S);
    var shape = ['pupil', 'pupil'];
    var fx = {};            // effect -> { from, until }
    var timers = {};
    var sleep = 'awake', asleepSince = 0;
    var mood = null, moodUntil = 0, felt = null;
    var hold = null, presses = [], hurt = 0, hurtAt = 0, hits = [0, 0], patch = null;
    var ownShades = null, incog = false, still = true;
    var gaze = { x: null, y: null };
    var swirl = { last: null, turned: 0, from: 0 }, tickle = { dir: 0, flips: [] }, hoverSince = 0, hoverShy = false;
    var measure = null;

    function later(name, ms, fn) {
      clearTimeout(timers[name]);
      timers[name] = setTimeout(function () { timers[name] = 0; fn(); }, ms);
    }
    function cancel(name) { clearTimeout(timers[name]); timers[name] = 0; }
    function start(name, ms) { var now = performance.now(); fx[name] = { from: now, until: now + ms }; go(); }
    function stop(name) { if (fx[name]) { fx[name].until = 0; go(); } }
    function on(name, now) { return fx[name] && now < fx[name].until; }

    // ----- what the face is now -----
    // The resting face (awake, drowsy, asleep, a little sleepy at night),
    // with the face of the moment (a mood, a wince) over it.
    var POSES = {
      happy: { u: 0.32, l: 0.85, s: 1.06, bo: 0.65, bl: -18, bt: -4 },
      laugh: { u: 0.42, l: 1, s: 1, bo: 0.75, bl: -24, bt: -6 },
      love: { u: 0.04, s: 1.05, blush: 1, shape: 'heart' },
      cute: { u: 0.04, s: 1.24, blush: 0.75 },
      shy: { u: 0.22, s: 1.08, blush: 1, look: [-0.35, 0.75] },
      wink: { u: 0, ru: 1, rl: 0.35, l: 0.2, s: 1.04, bo: 0.5, bl: -14 },
      excited: { u: 0, s: 1, shape: 'star', bo: 0.6, bl: -26 },
      yummy: { u: 0.3, l: 0.85, s: 1.04, look: [0, 0.6] },
      proud: { u: 0.1, s: 1, shades: 1 },
      surprised: { u: -0.02, s: 0.66, bo: 1, bl: -48, bt: -6 },
      scared: { u: 0, s: 0.52, bo: 1, bl: -28, bt: -18 },
      nervous: { u: 0.08, s: 0.84, bo: 0.9, bl: -16, bt: -12 },
      sad: { u: 0.36, tilt: -14, l: 0.08, bo: 0.9, bl: 4, bt: -18, look: [0, 0.75] },
      cry: { u: 0.32, tilt: -14, l: 0.28, bo: 0.95, bl: 2, bt: -20, look: [0, 0.4] },
      annoyed: { u: 0.52, l: 0.14, s: 0.92, bo: 0.9, bl: 14, bt: 5 },
      angry: { u: 0.3, tilt: 17, l: 0.12, s: 0.86, bo: 1, bl: 18, bt: 24, blush: 0.55 },
      curious: { u: 0.04, ls: 1.1, rs: 0.94, bo: 0.9, ba: 1, rot: 7 },
      confused: { u: 0.06, ls: 1.12, rs: 0.8, bo: 1, ba: 1.25, rot: -8 },
      sleepy: { u: 0.62, s: 0.96, look: [0, 0.5] },
      dizzy: { u: 0.18, shape: 'spiral' },
      ouch: { u: 0.4, l: 0.1, s: 0.92, bo: 0.85, bl: 10, bt: 8 },
      hug: { u: 0.46, l: 1, s: 1, blush: 1, bo: 0.6, bl: -20, bt: -6 },
      ko: { u: 0.1, shape: 'x', bo: 0.8, bl: -10, bt: -14 },
      grumpy: { u: 0.48, l: 0.18, s: 0.9, bo: 0.95, bl: 16, bt: 10 }
    };
    function base() { return sleep === 'asleep' ? 1 : sleep === 'drowsy' ? 0.45 : night ? 0.16 : 0; }
    // `keepLids`: all but the lids, which a blink or a wince has for a
    // moment.
    function settle(keepLids) {
      if (calm()) return;
      var now = performance.now();
      var p = mood && now < moodUntil ? POSES[mood] || {} : {};
      if (mood && now >= moodUntil) { mood = null; p = {}; }
      var b = base(), asleep = sleep === 'asleep';
      var u = p.u != null ? Math.max(p.u, asleep ? 1 : 0) : b;
      if (!keepLids) {
        S.lu.t = p.lu != null ? p.lu : u;
        S.ru.t = p.ru != null ? p.ru : u;
        S.ll.t = S.rl.t = 0;
        if (p.l != null) S.ll.t = S.rl.t = p.l;
        if (p.rl != null) S.rl.t = p.rl;
      }
      S.tilt.t = p.tilt || 0;
      S.bo.t = p.bo || 0;
      S.bl.t = p.bl || 0;
      S.bt.t = p.bt || 0;
      S.ba.t = p.ba || 0;
      S.rot.t = p.rot || 0;
      S.blush.t = p.blush || (hoverShy ? 0.8 : 0);
      if (!hold) {
        S.ls.t = p.ls != null ? p.ls : p.s != null ? p.s : 1;
        S.rs.t = p.rs != null ? p.rs : p.s != null ? p.s : 1;
      }
      setShape(0, patch && patch.side === 0 ? 'pupil' : p.shape || 'pupil');
      setShape(1, patch && patch.side === 1 ? 'pupil' : p.shape || 'pupil');
      var wantShades = p.shades ? 1 : (ownShades != null ? ownShades : incog) ? 1 : 0;
      S.shade.t = wantShades;
      if (p.look) { var k = p.look; aim(k[0] * REACH_X, k[1] * REACH_Y, k[0] * REACH_X, k[1] * REACH_Y); }
      else if (asleep) aim(0, 6, 0, 6);
      go();
    }
    function aim(lx, ly, rx, ry) { S.lx.t = lx; S.ly.t = ly; S.rx.t = rx; S.ry.t = ry; }
    function setShape(i, name) {
      if (shape[i] === name) return;
      shape[i] = name;
      [].forEach.call(shapes[i].firstChild.children, function (el) {
        el.setAttribute('display', el.getAttribute('class').indexOf('s-' + name) === 0 ? 'inline' : 'none');
      });
      pupils[i].style.opacity = name === 'pupil' ? '' : '0';
      // It pops in.
      var size = i ? S.rs : S.ls;
      size.v = Math.min(size.v, 0.35);
    }

    // The face of a mood, held for a while.
    // What a face brings along; a new face takes the last one's away.
    var FACE_FX = ['hearts', 'beat', 'sparkles', 'tears', 'sob', 'sweat', 'drool', 'anger', 'bang', 'what', 'tremble', 'bounce', 'sway', 'glint'];
    function feel(name, ms) {
      if (calm() || !POSES[name]) return;
      FACE_FX.forEach(function (f) { if (fx[f]) fx[f].until = 0; });
      // A sleepy face's "z"s go with it; a sleeping logo's stay.
      if (sleep !== 'asleep' && fx.zzz) fx.zzz.until = 0;
      cancel('glance'); cancel('hop2');
      mood = name;
      moodUntil = performance.now() + (ms || HOLD_LONG[name] || HOLD);
      later('mood', (ms || HOLD_LONG[name] || HOLD) + 30, settle);
      settle();
      var big = !tiny;
      switch (name) {
        case 'happy': hop(-90); break;
        case 'laugh': start('bounce', 1500); hop(-80); break;
        case 'love': start('hearts', 2600); start('beat', 2600); break;
        case 'cute': start('sway', 2400); hop(-60); break;
        case 'wink': hop(-70); if (big) start('sparkles', 700); break;
        case 'excited': hop(-140); later('hop2', 260, function () { hop(-110); }); start('sparkles', 2200); break;
        case 'yummy': start('drool', 2600); break;
        case 'proud': start('sparkles', 2000); hop(-60); break;
        case 'surprised': hop(-150); if (big) start('bang', 1400); break;
        case 'scared': start('tremble', 1800); start('sweat', 2400); break;
        case 'nervous': start('sweat', 2600); glanceAbout(3); break;
        case 'sad': S.by.t = 0; S.sy.v = 0.97; break;
        case 'cry': start('tears', Math.min(ms || 4400, 8000)); start('sob', 3600); break;
        case 'annoyed': sideEye(); break;
        case 'angry': start('anger', 2600); start('tremble', 900); break;
        case 'confused': if (big) start('what', 1800); break;
        case 'sleepy': if (big) start('zzz', 2400); slowBlink(); break;
        case 'dizzy': start('dizzy', 1600); break;
      }
    }
    function hop(v) { S.by.s += v * k(); go(); }
    function blink() { lids(1, 0.12, 90); }
    function lids(up, low, ms, side) {
      if (side == null || side === 0) { S.lu.t = up; S.ll.t = low; }
      if (side == null || side === 1) { S.ru.t = up; S.rl.t = low; }
      if (ms) later('lids', ms, settle);
      go();
    }
    function slowBlink() {
      S.lu.k = S.ru.k = 120;
      lids(0.92, 0, 900);
      later('slow', 1300, function () { S.lu.k = S.ru.k = 900; });
    }
    // An eye shut tight for a moment ("><"), the one pressed.
    function wince(side) {
      var now = performance.now();
      fx['wince' + side] = { from: now, until: now + 260 };
      lids(1, 0.3, 0, side);
      later('wince', 260, settle);
    }
    function glanceAbout(n) {
      if (!n) { settle(); return; }
      var dir = n % 2 ? 1 : -1;
      aim(dir * REACH_X, -4, dir * REACH_X, -4);
      go();
      later('glance', 420, function () { glanceAbout(n - 1); });
    }
    // "-_-": a look to the side, the pointer's if it is somewhere.
    function sideEye() {
      var r = svg.getBoundingClientRect();
      var dir = gaze.x != null && gaze.x < r.left + r.width / 2 ? -1 : 1;
      aim(dir * REACH_X, 6, dir * REACH_X, 6);
      go();
    }

    // ----- looking -----
    // Each eye looks at the point from where it is: close by, they cross.
    function look(x, y, reach, box) {
      if (calm() || sleep === 'asleep') return;
      if (mood && POSES[mood] && POSES[mood].look) return;
      var r = box || svg.getBoundingClientRect();
      if (!r.width) return;
      var t = [];
      for (var i = 0; i < 2; i++) {
        var L = LENS[i];
        var cx = r.left + L.px / 1024 * r.width, cy = r.top + L.py / 537 * r.height;
        var dx = x - cx, dy = y - cy, d = Math.sqrt(dx * dx + dy * dy) || 1;
        var k = reach != null ? reach : Math.min(1, d / (r.width * 1.6));
        t.push(dx / d * k * REACH_X, dy / d * k * REACH_Y);
      }
      aim(t[0], t[1], t[2], t[3]);
      // Right over the glasses the pupils grow a little: curious.
      if (!hold && !mood) {
        var over = x >= r.left && x <= r.right && y >= r.top && y <= r.bottom;
        S.ls.t = S.rs.t = over ? 1.12 : 1;
      }
      go();
    }

    // ----- the frame loop -----
    // One frame: 2 while springs move or quick effects play, 1 while only
    // slow ones do, 0 when all is still.
    var size = 1;
    function step(now, dt) {
      var moving = 0;
      for (var n = 0; n < names.length; n++) {
        var p = S[names[n]];
        p.s += (p.k * (p.t - p.v) - p.d * p.s) * dt;
        p.v += p.s * dt;
        if (Math.abs(p.t - p.v) > p.eps || Math.abs(p.s) > p.eps * 10) moving = 2;
      }
      for (var f in fx) if (fx[f] && now < fx[f].until) moving = Math.max(moving, LAZY[f] ? 1 : 2);
      if (on('tremble', now) || on('bounce', now) || on('sob', now) || on('sway', now)) size = k();
      draw(now);
      return moving;
    }
    // Each value is written only when it changed: most frames move the
    // pupils alone, and an unchanged write still costs the page a style pass.
    var shown = {};
    function show(el, key, value) {
      if (shown[key] === value) return;
      shown[key] = value;
      el.setAttribute('opacity', value);
    }
    function css(el, key, value) {
      if (shown[key] === value) return;
      shown[key] = value;
      el.style.transform = value;
    }
    function fade(el, key, value) {
      if (shown[key] === value) return;
      shown[key] = value;
      el.style.opacity = value;
    }
    function place(el, key, value) {
      if (shown[key] === value) return;
      shown[key] = value;
      el.setAttribute('transform', value);
    }
    function draw(now) {
      var dz = on('dizzy', now) ? (now - fx.dizzy.from) / 1000 : -1;
      var spin = dz >= 0 ? dz * 540 : 0;
      for (var i = 0; i < 2; i++) {
        var ox = i ? S.rx.v : S.lx.v, oy = i ? S.ry.v : S.ly.v, sz = i ? S.rs.v : S.ls.v;
        if (dz >= 0) {
          var a = dz * 9 + (i ? Math.PI : 0), rr = 22 * Math.min(1, (fx.dizzy.until - now) / 400);
          ox += Math.cos(a) * rr;
          oy += Math.sin(a) * rr * 0.8;
        }
        if (on('glint', now)) sz *= 1 + 0.06 * Math.sin((now - fx.glint.from) / 90);
        if (on('beat', now)) sz *= 1 + 0.1 * Math.max(0, Math.sin((now - fx.beat.from) / 1000 * Math.PI * 2.6));
        var tr = 'translate(' + ox.toFixed(2) + 'px,' + oy.toFixed(2) + 'px) scale(' + sz.toFixed(3) + ')';
        css(pupils[i], 'p' + i, tr);
        css(shapes[i], 'q' + i, shape[i] === 'pupil' ? '' : tr + (shape[i] === 'spiral' ? ' rotate(' + ((i ? -spin : spin) % 360).toFixed(1) + 'deg)' : ''));
        var up = i ? S.ru.v : S.lu.v, low = i ? S.rl.v : S.ll.v;
        var tilt = (i ? -1 : 1) * S.tilt.v;
        css(uppers[i], 'u' + i, 'translateY(' + (UP_OPEN + (UP_SHUT - UP_OPEN) * up).toFixed(1) + 'px)' + (Math.abs(tilt) > 0.05 ? ' rotate(' + tilt.toFixed(2) + 'deg)' : ''));
        css(lowers[i], 'l' + i, 'translateY(' + (LOW_OPEN * (1 - low)).toFixed(1) + 'px)');
        show(winces[i], 'w' + i, on('wince' + i, now) ? '1' : '0');
        // Brows: up or down, tipped towards the middle (angry) or away
        // (worried), the left one higher when curious.
        var L = LENS[i], sign = i ? -1 : 1;
        var by = -18 + S.bl.v + (i ? S.ba.v * 10 : -S.ba.v * 32);
        var bt = sign * S.bt.v + (i ? 0 : -S.ba.v * 6);
        place(brows[i], 'bp' + i, 'translate(' + L.cx + ' ' + by.toFixed(1) + ') rotate(' + bt.toFixed(1) + ')');
        show(brows[i], 'b' + i, Math.max(0, Math.min(1, S.bo.v)).toFixed(2));
      }
      fade(glare, 'glare', Math.max(0, Math.min(1, Math.max(S.lu.v, S.ru.v, S.ll.v) * 1.4)).toFixed(2));
      fade(shades, 'shades', Math.max(0, Math.min(1, S.shade.v * 1.6)).toFixed(2));
      css(shades, 'sh', 'translateY(' + (-560 * (1 - S.shade.v)).toFixed(1) + 'px)');
      show(blush, 'blush', Math.max(0, Math.min(1, S.blush.v)).toFixed(2));
      drawPatch(now);
      drawFx(now);
      // The whole logo: where it is pulled or hops to, how it is squeezed
      // or stretched, tipped; shaking when it laughs, sobs or trembles.
      var bx = S.bx.v, by2 = S.by.v, kk = size;
      if (on('tremble', now)) { bx += Math.sin(now / 21) * 2.2 * kk; by2 += Math.cos(now / 17) * 1.2 * kk; }
      if (on('bounce', now)) by2 -= Math.abs(Math.sin((now - fx.bounce.from) / 1000 * Math.PI * 6)) * 5 * kk;
      if (on('sob', now)) by2 += Math.max(0, Math.sin((now - fx.sob.from) / 1000 * Math.PI * 3.4)) * 3 * kk;
      if (on('sway', now)) bx += Math.sin((now - fx.sway.from) / 1000 * Math.PI * 2.5) * 2 * kk;
      var rot = S.rot.v + (on('sway', now) ? Math.sin((now - fx.sway.from) / 1000 * Math.PI * 2.5) * 4 : 0);
      css(svg, 'svg', 'translate(' + bx.toFixed(2) + 'px,' + by2.toFixed(2) + 'px) scale(' +
        (S.zoom.v * S.sx.v).toFixed(4) + ',' + (S.zoom.v * S.sy.v).toFixed(4) + ')' + (Math.abs(rot) > 0.05 ? ' rotate(' + rot.toFixed(2) + 'deg)' : ''));
    }
    function drawPatch(now) {
      var p = S.patch.v;
      if (p < 0.002 && !patch) { show(patchEl, 'patch', '0'); return; }
      show(patchEl, 'patch', Math.max(0, Math.min(1, p * 3)).toFixed(2));
      var side = patch ? patch.side : patchEl.dataset.side === '1' ? 1 : 0;
      var lift = on('peek', now) ? Math.max(0, Math.sin((now - fx.peek.from) / 1000 * Math.PI * 2)) * 16 : 0;
      var swing = S.patch.s * 0.02;
      place(patchEl, 'pp', (side ? 'translate(1011 0) scale(-1 1) ' : '') + 'translate(0 ' + (-520 * (1 - p)).toFixed(1) + ')');
      place(patchIn, 'pi', 'rotate(' + (swing - lift).toFixed(2) + ' 176 158)');
    }
    // The little things around the face: each from where it starts, by how
    // long it has been on.
    function drawFx(now) {
      var t;
      // Tears: two drops from each eye, falling down the cheek in turn.
      for (var i = 0; i < 4; i++) {
        var el = tears[i];
        if (!on('tears', now)) { show(el, 't' + i, '0'); continue; }
        t = ((now - fx.tears.from) / 900 + (i % 2) * 0.5) % 1;
        var L = LENS[i < 2 ? 0 : 1], x = L.cx + (i < 2 ? -70 : 70) + (i % 2 ? 18 : 0);
        el.setAttribute('transform', 'translate(' + x + ' ' + (L.cy + 150 + t * 190).toFixed(1) + ') scale(' + (0.8 + t * 0.5).toFixed(2) + ')');
        show(el, 't' + i, (t < 0.15 ? t / 0.15 : t > 0.8 ? (1 - t) / 0.2 : 1).toFixed(2));
      }
      // Hearts going up.
      fxHearts.forEach(function (el, j) {
        if (!on('hearts', now)) { show(el, 'h' + j, '0'); return; }
        var t2 = ((now - fx.hearts.from) / 1300 + j / 3) % 1;
        var x2 = 505 + (j - 1) * 120 + Math.sin(t2 * 6 + j) * 18, y2 = 10 - t2 * 170;
        el.setAttribute('transform', 'translate(' + x2.toFixed(1) + ' ' + y2.toFixed(1) + ') scale(' + (0.6 + t2 * 0.5).toFixed(2) + ')');
        show(el, 'h' + j, (t2 < 0.2 ? t2 / 0.2 : (1 - t2)).toFixed(2));
      });
      // Sparkles twinkling around.
      var SPOTS = [[80, 30], [960, 60], [940, 430], [70, 420]];
      fxSparkles.forEach(function (el, j) {
        if (!on('sparkles', now)) { show(el, 's' + j, '0'); return; }
        var t3 = Math.max(0, Math.sin((now - fx.sparkles.from) / 1000 * Math.PI * 2.2 - j * 1.3));
        el.setAttribute('transform', 'translate(' + SPOTS[j][0] + ' ' + SPOTS[j][1] + ') scale(' + (0.3 + t3 * 0.9).toFixed(2) + ') rotate(' + (t3 * 40).toFixed(0) + ')');
        show(el, 's' + j, t3.toFixed(2));
      });
      // "z"s going up from a sleeping logo.
      fxZ.forEach(function (el, j) {
        if (!on('zzz', now)) { show(el, 'z' + j, sleep === 'asleep' && j === 0 && !tiny ? '0.55' : '0'); if (sleep === 'asleep' && j === 0) place(el, 'zp', 'translate(905 10) scale(1.1)'); return; }
        var t4 = ((now - fx.zzz.from) / 2400 + j / 3) % 1;
        place(el, 'zp' + (j || ''), 'translate(' + (880 + t4 * 110).toFixed(1) + ' ' + (40 - t4 * 150).toFixed(1) + ') scale(' + (0.7 + t4 * 0.9).toFixed(2) + ')');
        show(el, 'z' + j, (t4 < 0.2 ? t4 / 0.2 : (1 - t4) / 0.8).toFixed(2));
      });
      // The anger mark, beating.
      if (on('anger', now)) {
        t = (now - fx.anger.from) / 1000;
        fxAnger.setAttribute('transform', 'translate(944 6) scale(' + (Math.min(1, t * 6) * (1 + 0.14 * Math.sin(t * 14))).toFixed(2) + ')');
        show(fxAnger, 'anger', '1');
      } else show(fxAnger, 'anger', '0');
      // A sweat drop sliding down beside the right lens.
      if (on('sweat', now)) {
        t = Math.min(1, (now - fx.sweat.from) / (fx.sweat.until - fx.sweat.from));
        fxSweat.setAttribute('transform', 'translate(968 ' + (70 + t * 60).toFixed(1) + ') scale(' + Math.min(1, t * 5).toFixed(2) + ')');
        show(fxSweat, 'sweat', (t > 0.8 ? (1 - t) / 0.2 : 1).toFixed(2));
      } else show(fxSweat, 'sweat', '0');
      // A drop of drool between the cheeks.
      if (on('drool', now)) {
        t = ((now - fx.drool.from) / 1300) % 1;
        fxDrool.setAttribute('transform', 'translate(505 ' + (470 + t * 40).toFixed(1) + ') scale(' + (0.4 + t * 0.6).toFixed(2) + ',' + (0.4 + t * 0.9).toFixed(2) + ')');
        show(fxDrool, 'drool', (t > 0.85 ? (1 - t) / 0.15 : 1).toFixed(2));
      } else show(fxDrool, 'drool', '0');
      // "!" and "?" pop up over the glasses.
      [['bang', fxBang, 505, -40, 0], ['what', fxWhat, 900, -40, 1]].forEach(function (m) {
        if (!on(m[0], now)) { show(m[1], m[0], '0'); return; }
        var t5 = (now - fx[m[0]].from) / 1000, left = (fx[m[0]].until - now) / 1000;
        var pop = t5 < 0.25 ? 1.25 * Math.sin(t5 / 0.25 * Math.PI / 2) : 1 + 0.25 * Math.exp(-(t5 - 0.25) * 8) * Math.cos((t5 - 0.25) * 20);
        var wob = m[4] ? Math.sin(t5 * 7) * 10 : 0;
        m[1].setAttribute('transform', 'translate(' + m[2] + ' ' + m[3] + ') scale(' + pop.toFixed(2) + ') rotate(' + wob.toFixed(1) + ')');
        show(m[1], m[0], Math.min(1, left / 0.25).toFixed(2));
      });
    }

    // ----- sleep -----
    // One timer, set for when the next step is due; activity in between
    // only moves the time it finds when it fires.
    function checkSleep(again) {
      if (document.hidden || calm() || opts.sleepless || sleep === 'asleep') { cancel('sleep'); return; }
      if (timers.sleep && !again) return;
      var idle = Date.now() - lastActive;
      var next = idle >= ASLEEP ? 'asleep' : idle >= DROWSY ? 'drowsy' : 'awake';
      if (next !== sleep) {
        sleep = next;
        if (sleep === 'asleep') fallAsleep();
        else if (sleep === 'drowsy') { aim(0, 10, 0, 10); settle(); slowBlink(); }
        else settle();
      }
      if (sleep !== 'asleep') later('sleep', (sleep === 'awake' ? DROWSY : ASLEEP) - idle + 50, function () { checkSleep(true); });
    }
    function fallAsleep() {
      mood = null;
      asleepSince = Date.now();
      svg.dataset.asleep = '';
      S.lu.k = S.ru.k = 90;
      settle();
      later('slow', 1600, function () { S.lu.k = S.ru.k = 900; });
      if (!tiny) start('zzz', ZZZ_FOR);
    }
    // Pressed while asleep: they start, wide-eyed, then grumble a moment.
    function wake() {
      sleep = 'awake';
      delete svg.dataset.asleep;
      stop('zzz');
      lastActive = Date.now();
      feel('surprised', 650);
      later('grumble', 650, function () { feel('grumpy', 1300); });
      later('woken', 2000, function () { blink(); checkSleep(); });
    }
    // Something happened near them while they sleep: they stir, no more.
    var stirredAt = 0, peekedAt = 0;
    function stir(peek) {
      var now = Date.now();
      if (now - stirredAt >= 2500) {
        stirredAt = now;
        if (!tiny) start('zzz', 2400);
      }
      if (peek && now - peekedAt >= 2500) {
        peekedAt = now;
        // One eye opens a crack, looks, and shuts again.
        S.ru.k = 200;
        S.ru.t = 0.7;
        aim(0, 6, 10, 14);
        go();
        later('peek', 1100, function () { S.ru.t = 1; go(); later('slow', 600, function () { S.ru.k = 900; }); });
      }
    }

    // ----- presses, pulls and hidden things -----
    function sideOf(x, y) {
      var r = svg.getBoundingClientRect();
      var ux = (x - r.left) / r.width * 1024, uy = (y - r.top) / r.height * 537;
      for (var i = 0; i < 2; i++) {
        var L = LENS[i], dx = (ux - L.cx) / L.rx, dy = (uy - L.cy) / L.ry;
        if (dx * dx + dy * dy <= 1) return i;
      }
      return ux < 512 ? -1 : -2;
    }
    function hurtNow() {
      var t = Date.now();
      hurt = Math.max(0, hurt - (t - hurtAt) / HURT_EASES);
      hurtAt = t;
      return hurt;
    }
    function struck(e) {
      var side = sideOf(e.clientX, e.clientY);
      var half = side >= 0 ? side : side === -1 ? 0 : 1;
      hits[half]++;
      hurtNow();
      hurt += 1;
      if (patch) {
        // Patched, they have learned: they duck out of the way.
        dodge(e);
        if (hurt >= BLIND + 5) knockOut();
        return;
      }
      if (side >= 0) wince(side); else blink();
      var now = Date.now();
      presses = presses.filter(function (at) { return now - at < 1400; });
      presses.push(now);
      if (hurt >= BLIND) { blind(hits[0] >= hits[1] ? 0 : 1); return; }
      if (presses.length >= 4) { presses = []; feel('dizzy', 1600); return; }
      if (hurt >= ANGRY) feel('angry', 2600);
      else if (hurt >= CROSS) feel('ouch', 2200);
    }
    function blind(side) {
      hurt = ANGRY;
      // Struck once too often: that eye sees stars, then a patch comes down
      // on it ("đánh nhiều quá thì nó sẽ bị đui một bên, mang bịt mắt cướp biển").
      setShape(side, 'x');
      lids(0.2, 0, 0, side);
      start('tremble', 500);
      later('patch', 650, function () {
        patch = { side: side, until: Date.now() + PATCH_FOR };
        patchEl.dataset.side = String(side);
        S.patch.v = 0; S.patch.s = 0; S.patch.t = 1;
        S.sy.v = 0.9;
        feel('grumpy', 1600);
        later('patchPeek', PATCH_FOR - 2600, function () { start('peek', 1400); });
        later('patchOff', PATCH_FOR, patchOff);
        go();
      });
    }
    function patchOff() {
      if (!patch) return;
      S.patch.t = 0;
      S.patch.s = -6;
      later('patchGone', 700, function () { patch = null; hits = [0, 0]; hurt = 0; settle(); blink(); hop(-80); });
      go();
    }
    function dodge(e) {
      var r = svg.getBoundingClientRect(), kk = k();
      var dir = e.clientX < r.left + r.width / 2 ? 1 : -1;
      S.bx.v += dir * 26 * kk;
      S.by.v -= 8 * kk;
      S.bx.s += dir * 300 * kk;
      go();
    }
    function knockOut() {
      hurt = ANGRY;
      feel('ko', 2600);
      start('tremble', 400);
      S.sy.v = 0.86;
      later('up', 2600, function () { blink(); hop(-60); });
    }

    svg.addEventListener('pointerdown', function (e) {
      if (e.button !== 0) return;
      lastActive = Date.now();
      if (calm()) return;
      if (sleep === 'asleep') { wake(); return; }
      activeNow();
      if (!running) go();
      hold = { x: e.clientX, y: e.clientY, id: e.pointerId, moved: false, at: Date.now() };
      try { svg.setPointerCapture(e.pointerId); } catch (err) { /* gone already */ }
      svg.classList.add('held');
      S.sx.t = 0.94;
      S.sy.t = 0.94;
      struck(e);
      // Held still a while: a hug.
      later('hug', 900, function () {
        if (!hold || hold.moved || patch) return;
        hold.hug = true;
        feel('hug', 60000);
        start('hearts', 60000);
      });
    });
    svg.addEventListener('pointermove', function (e) {
      if (!hold || e.pointerId !== hold.id) return;
      var dx = e.clientX - hold.x, dy = e.clientY - hold.y, d = Math.sqrt(dx * dx + dy * dy);
      if (!hold.moved && d < 5) return;
      hold.moved = true;
      cancel('hug');
      // They follow less and less, like a rubber band, and stretch toward
      // the pointer.
      var MAX = 30 * k(), f = d ? MAX * Math.tanh(d / (MAX * 2.2)) / d : 0;
      S.bx.t = dx * f;
      S.by.t = dy * f;
      var stretch = Math.min(0.12, d / 900), hx = Math.abs(dx) / (d || 1), hy = Math.abs(dy) / (d || 1);
      S.sx.t = 1 + stretch * hx - stretch * 0.5 * hy;
      S.sy.t = 1 + stretch * hy - stretch * 0.5 * hx;
      S.ls.t = S.rs.t = 0.82;
      lids(0, 0, 0);
    });
    var release = function (e) {
      if (!hold || (e && e.pointerId !== hold.id)) return;
      var pulled = hold.moved, hugged = hold.hug;
      hold = null;
      cancel('hug');
      svg.classList.remove('held');
      S.bx.t = 0; S.by.t = 0; S.sx.t = 1; S.sy.t = 1;
      if (hugged) { stop('hearts'); feel('happy', 900); }
      else settle(!pulled);
      go();
      if (pulled) later('blink', 160, blink);
    };
    svg.addEventListener('pointerup', release);
    svg.addEventListener('pointercancel', release);
    svg.addEventListener('lostpointercapture', release);
    svg.addEventListener('dblclick', function (e) {
      e.preventDefault();
      if (sleep === 'asleep') return;
      var wear = !(ownShades != null ? ownShades : incog);
      ownShades = wear;
      svg.dataset.shades = wear ? 'on' : 'off';
      S.shade.t = wear ? 1 : 0;
      S.sy.t = 0.9;
      later('shadeNod', 90, function () { S.sy.t = 1; go(); });
      go();
    });

    // The pointer near them: two quick turns round the logo make it dizzy;
    // rubbing back and forth over it tickles; resting on it makes it shy.
    var hoverShy = false;
    function pointer(e) {
      gaze.x = e.clientX; gaze.y = e.clientY;
      if (calm()) return;
      if (sleep === 'asleep') {
        var r0 = svg.getBoundingClientRect();
        if (Math.abs(e.clientX - (r0.left + r0.width / 2)) < r0.width * 1.5 && Math.abs(e.clientY - (r0.top + r0.height / 2)) < r0.height * 2.5) stir(false);
        return;
      }
      if (hold) return;
      var r = svg.getBoundingClientRect();
      look(e.clientX, e.clientY, null, r);
      var cx = r.left + r.width / 2, cy = r.top + r.height / 2;
      var now = performance.now();
      // Turns round the middle, if the pointer stays near.
      var near = Math.abs(e.clientX - cx) < r.width * 1.4 && Math.abs(e.clientY - cy) < r.height * 2.2;
      var angle = Math.atan2(e.clientY - cy, e.clientX - cx);
      if (near && swirl.last != null && now - swirl.at < 200) {
        var da = angle - swirl.last;
        if (da > Math.PI) da -= 2 * Math.PI;
        if (da < -Math.PI) da += 2 * Math.PI;
        if (now - swirl.from > 2200) { swirl.turned = 0; swirl.from = now; }
        swirl.turned += da;
        if (Math.abs(swirl.turned) > Math.PI * 4 && mood !== 'dizzy') { swirl.turned = 0; feel('dizzy', 1800); }
      } else { swirl.turned = 0; swirl.from = now; }
      swirl.last = near ? angle : null;
      swirl.at = now;
      // Back and forth over it.
      var over = e.clientX >= r.left && e.clientX <= r.right && e.clientY >= r.top && e.clientY <= r.bottom;
      if (over && e.movementX) {
        var dir = e.movementX > 0 ? 1 : -1;
        if (tickle.dir && dir !== tickle.dir) {
          tickle.flips = tickle.flips.filter(function (at) { return now - at < 1100; });
          tickle.flips.push(now);
          if (tickle.flips.length >= 6 && mood !== 'laugh') { tickle.flips = []; feel('laugh', 2000); }
        }
        tickle.dir = dir;
      }
      // Resting on it.
      // One timer while it stays there, not one per move: when it fires it
      // waits on if the pointer moved since.
      if (over) {
        if (!hoverSince) { hoverSince = now; restShy(3000); }
        hoverMoved = now;
      } else if (hoverSince) {
        hoverSince = 0;
        cancel('shy');
        if (hoverShy) { hoverShy = false; settle(); }
      }
    }

    var hoverMoved = 0;
    function restShy(ms) {
      later('shy', ms, function () {
        if (!hoverSince) return;
        var rested = performance.now() - hoverMoved;
        if (rested < 2950) { restShy(3000 - rested); return; }
        if (!hold && !mood && sleep === 'awake') { hoverShy = true; settle(); start('glint', 600); }
      });
    }

    function activeNow() {
      lastActive = Date.now();
      if (sleep === 'drowsy') { sleep = 'awake'; S.ls.v = S.rs.v = 0.86; settle(); later('woke', 220, blink); checkSleep(true); }
      else checkSleep();
    }

    // Blinks every 2.6 to 6.8 s, sometimes twice; now and then, left alone,
    // a look about.
    function nextBlink() {
      cancel('blink');
      if (document.hidden || calm()) return;
      later('blinkNext', 2600 + Math.random() * 4200, function () {
        if (sleep !== 'asleep' && !hold && !(mood && POSES[mood].u >= 0.9)) {
          blink();
          if (Math.random() < 0.18) later('blink2', 260, blink);
          if (sleep === 'awake' && !mood && Date.now() - lastActive > 12000 && Math.random() < 0.25) glanceAbout(2);
        }
        nextBlink();
      });
    }

    var me = {
      svg: svg,
      pointer: pointer,
      active: activeNow,
      isAsleep: function () { return sleep === 'asleep'; },
      boot: function (incognito) {
        incog = !!incognito;
        hat.innerHTML = '';
        var day = opts.occasion !== false && occasion(new Date());
        if (day && HATS[day]) { hat.innerHTML = HATS[day]; hat.setAttribute('display', 'inline'); svg.dataset.hat = day; }
        else { hat.setAttribute('display', 'none'); delete svg.dataset.hat; }
        if (ownShades == null) { S.shade.v = S.shade.t = incog ? 1 : 0; S.shade.s = 0; }
        if (calm()) {
          svg.dataset.still = '';
          Object.keys(timers).forEach(cancel);
          names.forEach(function (n) { var p = S[n]; p.v = p.t = p.rest; p.s = 0; });
          fx = {};
          mood = null; patch = null; sleep = 'awake'; delete svg.dataset.asleep;
          setShape(0, 'pupil'); setShape(1, 'pupil');
          shown = {};
          [svg, shades, glare].concat(pupils, shapes, uppers, lowers).forEach(function (el) { el.style.transform = ''; el.style.opacity = ''; });
          [blush, patchEl].concat(brows, winces, tears, fxHearts, fxSparkles, fxZ, [fxAnger, fxSweat, fxDrool, fxBang, fxWhat]).forEach(function (el) { el.setAttribute('opacity', '0'); });
          still = true;
          return;
        }
        delete svg.dataset.still;
        // Turned lively again: a little hop to say so.
        if (still && me.booted) { hop(-90); later('hello', 300, blink); }
        still = false;
        me.booted = true;
        if (!timers.blinkNext) nextBlink();
        checkSleep();
        settle();
      },
      // The logo went to its perch or came home (`before`: where it was):
      // it hops there, and looks about when a new picture came.
      moved: function (before, hopping) {
        if (calm() || !before.width) return;
        css(svg, 'svg', '');
        var after = svg.getBoundingClientRect();
        if (!after.width) return;
        S.bx.v = before.left + before.width / 2 - (after.left + after.width / 2);
        S.by.v = before.top + before.height / 2 - (after.top + after.height / 2);
        S.zoom.v = before.width / after.width;
        S.bx.t = 0; S.by.t = 0; S.zoom.t = 1;
        draw(performance.now());
        go();
        if (hopping && sleep !== 'asleep') {
          S.ls.t = S.rs.t = 1.16;
          later('hopBack', 450, function () { S.ls.t = S.rs.t = 1; blink(); });
        }
      },
      // Looking at a point (a row of the suggestions, a tile).
      lookAt: function (x, y, reach) {
        if (calm()) return;
        if (sleep === 'asleep') { stir(true); return; }
        activeNow();
        look(x, y, reach == null ? 0.9 : reach);
      },
      // Back to looking ahead (the pointer left the page a while ago).
      center: function () {
        if (calm() || sleep === 'asleep' || (mood && POSES[mood].look)) return;
        aim(0, 0, 0, 0);
        go();
      },
      // Following the caret in a box being typed in; asleep, they only peek.
      reading: function (input) {
        if (calm()) return;
        if (sleep === 'asleep') { stir(true); return; }
        activeNow();
        measure = measure || document.createElement('canvas').getContext('2d');
        var r = input.getBoundingClientRect(), cs = getComputedStyle(input);
        measure.font = cs.fontWeight + ' ' + cs.fontSize + ' ' + cs.fontFamily;
        var end = input.selectionEnd == null ? input.value.length : input.selectionEnd;
        var x = Math.min(r.right - 4, r.left + measure.measureText(input.value.slice(0, end)).width - input.scrollLeft);
        look(x, r.top + r.height / 2, 0.85);
      },
      // Out of sight: their timers stop; back: a logo left long enough is
      // asleep, and does not wake by itself.
      seen: function () {
        if (document.hidden) { cancel('blinkNext'); cancel('sleep'); return; }
        if (calm()) return;
        nextBlink();
        checkSleep(true);
      },
      feel: function (name, ms) {
        if (calm()) return;
        if (sleep === 'asleep') { stir(true); return; }
        activeNow();
        if (name) feel(name, ms);
        else if (mood && !hold) { mood = null; settle(); }
      },
      mood: function () { return mood; },
      // A search went, a tile came back.
      happy: function () { me.feel('happy', 900); },
      blink: function () { if (!calm() && sleep !== 'asleep') blink(); },
      oops: function (x, y) {
        if (sleep === 'asleep') { stir(true); return; }
        activeNow();
        look(x, y, 1);
        blink();
        feel('sad', 1100);
      },
      // For the tests: what they are up to.
      state: function () { return { sleep: sleep, mood: mood, patch: patch ? LENS[patch.side].side : null, shapes: shape.slice(), hurt: Math.round(hurtNow() * 10) / 10, hat: svg.dataset.hat || null }; }
    };
    me.step = step;
    all.push(me);
    return me;
  }

  // ----- the shared loop and the page's own events -----

  function go() {
    if (calm() || document.hidden) return;
    if (!running) { running = true; lastFrame = 0; requestAnimationFrame(frame); }
  }
  function frame(now) {
    if (calm() || document.hidden) { running = false; return; }
    var dt = Math.min(0.034, lastFrame ? (now - lastFrame) / 1000 : 0.016);
    lastFrame = now;
    var moving = 0;
    for (var i = 0; i < all.length; i++) moving = Math.max(moving, all[i].step(now, dt));
    if (!moving) { running = false; return; }
    if (moving === 2) requestAnimationFrame(frame);
    else setTimeout(function () { requestAnimationFrame(frame); }, 28);
  }

  addEventListener('pointermove', function (e) {
    for (var i = 0; i < all.length; i++) {
      if (!all[i].isAsleep()) all[i].active();
      all[i].pointer(e);
    }
  }, { passive: true });
  addEventListener('wheel', function () { all.forEach(function (m) { if (!m.isAsleep()) m.active(); }); }, { passive: true });
  addEventListener('keydown', function () { all.forEach(function (m) { if (!m.isAsleep()) m.active(); }); }, true);
  // When the pointer leaves the page the eyes keep looking that way for a
  // moment, then come back.
  var away = 0;
  document.documentElement.addEventListener('pointerleave', function () {
    clearTimeout(away);
    away = setTimeout(function () { all.forEach(function (m) { m.center(); }); }, 2500);
  });
  document.documentElement.addEventListener('pointerenter', function () { clearTimeout(away); });
  // Out of sight nothing runs; back in sight, a logo left long enough is
  // asleep: it does not wake by itself.
  document.addEventListener('visibilitychange', function () {
    all.forEach(function (m) { m.seen(); });
    if (!document.hidden) go();
  });

  window.SkanEyes = {
    make: make,
    all: all,
    occasion: occasion,
    set calm(fn) { api.calm = fn; },
    // For the tests: how long things take.
    times: { DROWSY: DROWSY, ASLEEP: ASLEEP, PATCH_FOR: PATCH_FOR }
  };
})();
