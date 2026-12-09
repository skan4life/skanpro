// Saved passwords in a web page (D-110). Runs in every top-level page,
// after page.js (crates/skanpro/src/web.rs, KEYS_SCRIPT). It tells the
// browser where the sign-in field in use is, so that the browser can hang
// its own list of saved accounts under it, and when a sign-in is sent, so
// that the browser can offer to keep the password. It fills in an account
// only when the browser asks, which it does only when the person pressed
// that account in the browser's own list: the page never learns of the
// others. Everything it sends is a hint that the browser checks.
(function () {
  'use strict';
  if (window.top !== window || !/^https?:$/.test(location.protocol)) return;
  var post = function (o) { try { window.ipc.postMessage(JSON.stringify(o)); } catch (e) {} };
  // Taken now, before the page's own scripts could change them.
  var Input = window.HTMLInputElement;
  var valueOf = Object.getOwnPropertyDescriptor(Input.prototype, 'value');
  var setValue = valueOf.set, getValue = valueOf.get;
  var Ev = window.Event;
  var setAttr = window.Element.prototype.setAttribute;
  var MAX_USER = 512, MAX_PASS = 1024;

  var textTypes = { '': 1, text: 1, email: 1, tel: 1, number: 1 };
  var userWords = /user|login|log-in|signin|sign-in|email|e-mail|mail|account|phone|identifier|tai-?khoan|taikhoan|ten-?dang-?nhap/i;

  function shown(el) {
    if (!el || !el.isConnected || el.disabled) return false;
    if (!el.getClientRects().length) return false;
    var style = getComputedStyle(el);
    return style.visibility !== 'hidden' && style.display !== 'none' && Number(style.opacity) !== 0;
  }
  function isPass(el) { return el instanceof Input && el.type === 'password'; }
  function isText(el) { return el instanceof Input && textTypes[el.type] === 1; }
  function value(el) { try { return getValue.call(el); } catch (e) { return ''; } }
  // The form a field belongs to, or the page when it has none.
  function scope(el) { return el.form || (el.closest && el.closest('form')) || document; }
  function fields(root) { return Array.prototype.slice.call(root.querySelectorAll('input')).filter(shown); }
  function passwords(root) { return fields(root).filter(isPass); }
  // The text field just before a password field: the username.
  function userBefore(pass) {
    var list = fields(scope(pass));
    for (var i = list.indexOf(pass) - 1; i >= 0; i--) if (isText(list[i])) return list[i];
    return null;
  }
  // Where SKANPro keeps sign-ins for this site, its own list hangs under
  // the name field; the engine's list of what was typed there before would
  // stand over it. Such a field is told not to offer that ("off"); what it
  // said before is kept here, and is what this script goes by.
  var mine = false, muted = new WeakMap();
  function auto(el) { return muted.has(el) ? muted.get(el) : el.autocomplete; }
  function mute(el) {
    if (!mine || !isText(el) || muted.has(el)) return;
    muted.set(el, el.autocomplete);
    try { setAttr.call(el, 'autocomplete', 'off'); } catch (e) {}
  }
  function hints(el) { return [auto(el), el.name, el.id, el.getAttribute('aria-label'), el.placeholder].join(' '); }
  // What a field is for a sign-in: the password, the username, or nothing.
  function kindOf(el) {
    if (isPass(el)) return /new-password/.test(auto(el)) ? null : 'pass';
    if (!isText(el)) return null;
    if (/\b(username|email|webauthn)\b/.test(auto(el))) return 'user';
    var root = scope(el);
    var pass = passwords(root);
    if (pass.length && userBefore(pass[0]) === el) return 'user';
    // A first step that asks for the name alone (then the password).
    var texts = fields(root).filter(isText);
    if (!pass.length && texts.length <= 2 && root !== document && userWords.test(hints(el))) return 'user';
    return null;
  }

  // `quiet`: the field just filled in. The keyboard coming back to it
  // (from the browser's list) does not put the list up again; a press on
  // it, the down arrow or emptying it does.
  var current = null, kind = null, last = null, quiet = null, said = '', away = 0, frame = 0;
  function rect(el) {
    var r = el.getBoundingClientRect();
    return { x: r.left, y: r.top, w: r.width, h: r.height, dpr: window.devicePixelRatio || 1 };
  }
  function tell(type) {
    if (!current) return;
    var r = rect(current);
    var o = { t: type, kind: kind, x: Math.round(r.x * 10) / 10, y: Math.round(r.y * 10) / 10, w: Math.round(r.w * 10) / 10, h: Math.round(r.h * 10) / 10, dpr: r.dpr };
    var key = JSON.stringify(o);
    if (type === 'pw.move' && key === said) return;
    said = key;
    post(o);
  }
  function leave() {
    if (!current) return;
    current = null;
    said = '';
    post({ t: 'pw.away' });
  }
  function enter(el) {
    var k = kindOf(el);
    if (!k) return;
    if (k === 'user') mute(el);
    clearTimeout(away);
    current = el;
    last = el;
    kind = k;
    said = '';
    tell('pw.field');
  }

  document.addEventListener('focusin', function (e) {
    if (e.target === quiet) return;
    quiet = null;
    if (e.target !== current) enter(e.target);
  }, true);
  // Pressed again while it has the keyboard (the list was put away). A
  // name field is told before the engine looks at it (D-110).
  document.addEventListener('pointerdown', function (e) {
    if (e.target === quiet) quiet = null;
    if (mine && e.target instanceof Input && kindOf(e.target) === 'user') mute(e.target);
    if (e.target === document.activeElement && e.target !== current) enter(e.target);
    else if (e.target === current) { said = ''; tell('pw.field'); }
  }, true);
  // The keyboard went elsewhere. Not at once: a press in the browser's
  // list may take it for a moment.
  document.addEventListener('focusout', function (e) {
    if (e.target !== current) return;
    clearTimeout(away);
    away = setTimeout(function () { if (document.activeElement !== current) leave(); }, 250);
  }, true);
  document.addEventListener('keydown', function (e) {
    if (!(e.target instanceof Input)) return;
    if (e.key === 'Escape' && current) { leave(); return; }
    if (e.key === 'ArrowDown' && !current && kindOf(e.target)) { enter(e.target); return; }
    if (e.key === 'Enter') sent(scope(e.target));
  }, true);
  // Typing: the person chose to type, the list goes. Emptied: it comes back.
  document.addEventListener('input', function (e) {
    if (!e.isTrusted) return;
    if (e.target === current && value(current) !== '') leave();
    else if (!current && e.target === last && value(last) === '') enter(last);
  }, true);
  var follow = function () {
    if (frame || !current) return;
    frame = requestAnimationFrame(function () {
      frame = 0;
      if (!current) return;
      if (!shown(current)) { leave(); return; }
      tell('pw.move');
    });
  };
  addEventListener('scroll', follow, { capture: true, passive: true });
  addEventListener('resize', follow, { passive: true });

  // ----- a sign-in is sent -----
  var lastSent = '', sentAt = 0;
  function sent(root) {
    var filled = fields(root).filter(function (el) { return isPass(el) && value(el) !== ''; });
    if (!filled.length && root !== document) {
      // Hidden by now (some pages hide the form as they send it).
      filled = Array.prototype.slice.call(root.querySelectorAll('input[type=password]')).filter(function (el) { return value(el) !== ''; });
    }
    if (!filled.length) {
      // The first step of two: the name alone.
      var user = fields(root).filter(function (el) { return kindOf(el) === 'user' && value(el) !== ''; })[0];
      if (user && value(user).length <= MAX_USER) post({ t: 'pw.user', user: value(user) });
      return;
    }
    // A new password and its repeat: the new one. Otherwise the one there is.
    var pass = value(filled[filled.length - 1]);
    var userField = userBefore(filled[0]);
    var user = userField ? value(userField) : '';
    if (pass.length > MAX_PASS || user.length > MAX_USER) return;
    var key = user + '\u0000' + pass;
    if (key === lastSent && Date.now() - sentAt < 3000) return;
    lastSent = key;
    sentAt = Date.now();
    post({ t: 'pw.sent', user: user, pass: pass });
    // A page that signs in without leaving: did the form go?
    [1500, 4000].forEach(function (ms) { setTimeout(look, ms); });
  }
  function look() { post({ t: 'pw.form', pass: passwords(document).length > 0 }); }
  document.addEventListener('submit', function (e) { if (e.target instanceof HTMLFormElement) sent(e.target); }, true);
  // Pages that sign in with a button and no form.
  document.addEventListener('pointerdown', function (e) {
    var button = e.target.closest && e.target.closest('button, input[type=submit], input[type=button], input[type=image], [role=button]');
    if (!button) return;
    var root = scope(button);
    if (passwords(root).some(function (el) { return value(el) !== ''; })) sent(root);
    else if (root !== document) sent(root);
  }, true);
  // Whether this page asks for a password: after a sign-in was sent, a
  // page that asks again means it did not work.
  addEventListener('load', function () { setTimeout(look, 300); });
  // A page with a sign-in form says so as soon as it is read, so that
  // the browser can say whether it keeps sign-ins for the site (`known`)
  // before the person clicks.
  function here() {
    if (document.querySelector('input[type=password], input[autocomplete~=username], input[autocomplete~=email], input[autocomplete~=webauthn]')) post({ t: 'pw.here' });
  }
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', here);
  else here();

  // ----- filling in, when the browser asks -----
  function put(el, text) {
    if (!el || el.readOnly || el.disabled) return;
    setValue.call(el, text);
    el.dispatchEvent(new Ev('input', { bubbles: true }));
    el.dispatchEvent(new Ev('change', { bubbles: true }));
  }
  function fill(origin, user, pass) {
    if (location.origin !== origin) return false;
    var el = last && last.isConnected ? last : null;
    if (!el) return false;
    var passField = isPass(el) ? el : passwords(scope(el))[0] || null;
    var userField = isPass(el) ? userBefore(el) : el;
    if (user) put(userField, user);
    if (pass) put(passField, pass);
    clearTimeout(away);
    if (current) leave();
    quiet = el;
    return true;
  }
  // The browser keeps sign-ins for this site.
  function known(origin) {
    if (location.origin !== origin) return false;
    mine = true;
    fields(document).filter(function (el) { return kindOf(el) === 'user'; }).forEach(mute);
    return true;
  }
  try {
    Object.defineProperty(window, '__skanproKeys', { value: Object.freeze({ fill: fill, known: known }), enumerable: false, configurable: false, writable: false });
  } catch (e) {}
})();
