// The passwords page (skanpro://passwords, D-110). pages.js boots it like
// every page of ours and hands its data here; the app keeps the vault and
// answers through window.__skanproPw. Passwords themselves come to this
// page only after Windows Hello said yes, one at a time, and are let go
// again after a short while.
(function () {
  'use strict';
  var state = null, t = null, post = null;
  var $ = function (id) { return document.getElementById(id); };
  var SHOW_FOR = 30000;
  // Passwords shown, by sign-in: { pass, timer }.
  var shown = {};
  // The sign-in open in the sheet (null: a new one).
  var editing = null;
  var justRemoved = false;
  var passkeyToGo = null;
  var SVG = 'http://www.w3.org/2000/svg';

  function icon(paths, box) {
    var svg = document.createElementNS(SVG, 'svg');
    svg.setAttribute('viewBox', box || '0 0 16 16');
    svg.setAttribute('aria-hidden', 'true');
    paths.forEach(function (d) {
      var el;
      if (d.c) { el = document.createElementNS(SVG, 'circle'); el.setAttribute('cx', d.c[0]); el.setAttribute('cy', d.c[1]); el.setAttribute('r', d.c[2]); }
      else if (d.r) { el = document.createElementNS(SVG, 'rect'); ['x', 'y', 'width', 'height', 'rx'].forEach(function (k, i) { el.setAttribute(k, d.r[i]); }); }
      else { el = document.createElementNS(SVG, 'path'); el.setAttribute('d', d); }
      svg.append(el);
    });
    return svg;
  }
  var EYE = ['M1.5 8S4 3.5 8 3.5 14.5 8 14.5 8 12 12.5 8 12.5 1.5 8 1.5 8z', { c: [8, 8, 2] }];
  var EYE_OFF = ['M1.5 8S4 3.5 8 3.5c1.2 0 2.3.4 3.2.9M14.5 8S12 12.5 8 12.5c-1.2 0-2.3-.4-3.2-.9', 'M2.5 13.5l11-11'];
  var COPY = [{ r: [5.5, 5.5, 8, 8, 2] }, 'M10.5 3.5v-.25a1.75 1.75 0 0 0-1.75-1.75h-4.5A1.75 1.75 0 0 0 2.5 3.25v4.5a1.75 1.75 0 0 0 1.75 1.75h.25'];
  var CHEVRON = ['M6 3.5 10.5 8 6 12.5'];

  function tool(paths, label, act) {
    var b = document.createElement('button');
    b.type = 'button';
    b.className = 'icon-btn';
    b.dataset.act = act;
    b.title = label;
    b.setAttribute('aria-label', label);
    b.append(icon(paths));
    return b;
  }

  function favicon(item) {
    var box = document.createElement('span');
    box.className = 'favicon';
    var letter = document.createElement('span');
    letter.className = 'letter';
    letter.style.setProperty('--tint', item.tint);
    letter.textContent = item.letter;
    if (item.icon) {
      var img = document.createElement('img');
      img.alt = '';
      img.src = item.icon;
      img.addEventListener('error', function () { img.replaceWith(letter); });
      box.append(img);
    } else {
      box.append(letter);
    }
    return box;
  }

  function dots(n) { return new Array((n || 8) + 1).join('•'); }

  var toastTimer = 0;
  function say(text, undo) {
    var toast = $('toast');
    $('toast-text').textContent = text;
    $('toast-undo').hidden = !undo;
    toast.hidden = true;
    void toast.offsetWidth;
    toast.hidden = false;
    clearTimeout(toastTimer);
    toastTimer = setTimeout(function () { toast.hidden = true; }, undo ? 6000 : 3200);
  }

  function forget(id) {
    var s = shown[id];
    if (!s) return;
    clearTimeout(s.timer);
    delete shown[id];
  }

  function matches(item, q) {
    if (!q) return true;
    return (item.host + ' ' + item.user + ' ' + item.note).toLowerCase().indexOf(q) >= 0;
  }

  // ----- the list -----

  function row(item) {
    var r = document.createElement('div');
    r.className = 'pw-row';
    r.dataset.id = item.id;
    r.tabIndex = 0;
    r.setAttribute('role', 'button');
    var text = document.createElement('span');
    text.className = 'text';
    var host = document.createElement('span');
    host.className = 'host';
    host.textContent = item.host.replace(/^www\./, '');
    var user = document.createElement('span');
    user.className = 'user';
    user.textContent = item.user || t('pw.no_user');
    text.append(host, user);
    var secret = document.createElement('span');
    secret.className = 'secret';
    var s = shown[item.id];
    secret.textContent = s ? s.pass : dots(item.length);
    if (s) secret.classList.add('open');
    var tools = document.createElement('span');
    tools.className = 'tools';
    tools.append(
      tool(s ? EYE_OFF : EYE, t(s ? 'passwords.hide' : 'passwords.reveal'), 'reveal'),
      tool(COPY, t('passwords.copy_pass'), 'copy')
    );
    var go = icon(CHEVRON);
    go.classList.add('go');
    r.append(favicon(item), text, secret, tools, go);
    return r;
  }

  function renderList() {
    var data = state.passwords || {};
    var items = data.items || [];
    var q = $('pw-q').value.trim().toLowerCase();
    var list = $('pw-list');
    list.textContent = '';
    var found = items.filter(function (item) { return matches(item, q); });
    found.forEach(function (item) { list.append(row(item)); });
    var ready = data.state === 'ready';
    list.hidden = !found.length;
    $('pw-empty').hidden = !ready || items.length > 0;
    $('pw-none-found').hidden = !items.length || found.length > 0;
    $('pw-none-found').textContent = t('passwords.none_found', { q: $('pw-q').value.trim() });
    $('pw-search').hidden = !items.length;
    // Gone from the vault: no longer shown.
    Object.keys(shown).forEach(function (id) { if (!items.some(function (i) { return String(i.id) === id; })) forget(id); });
  }

  function renderNotice() {
    var data = state.passwords || {};
    var notice = $('pw-notice'), act = $('pw-notice-act');
    var kind = data.state === 'incognito' ? 'incognito' : data.state === 'unreadable' ? 'unreadable' : (notice.dataset.kind === 'no-hello' ? 'no-hello' : '');
    notice.dataset.kind = kind;
    notice.hidden = !kind;
    if (!kind) return;
    var words = kind === 'incognito' ? [t('passwords.notice.incognito'), t('passwords.notice.incognito.text')]
      : kind === 'unreadable' ? [t('passwords.notice.unreadable'), t('passwords.notice.unreadable.text')]
      : [t('passwords.notice.no-hello'), t('passwords.notice.no-hello.text')];
    $('pw-notice-title').textContent = words[0];
    $('pw-notice-text').textContent = words[1];
    act.hidden = kind === 'incognito';
    act.textContent = kind === 'unreadable' ? t('passwords.notice.unreadable.button') : t('passwords.notice.no-hello.button');
  }

  function number(n) { return new Intl.NumberFormat(state.lang).format(n); }

  function renderResult() {
    var r = (state.passwords || {}).result;
    var box = $('pw-result');
    box.hidden = !r;
    if (!r) return;
    if (r.problem) {
      box.classList.remove('ok');
      $('pw-result-title').textContent = t('passwords.result.not_passwords');
      $('pw-result-text').textContent = t('passwords.result.not_passwords.text');
      return;
    }
    box.classList.add('ok');
    var m = r.merged || {};
    var parts = [];
    parts.push(t('passwords.result.added', { n: number(m.added || 0) }));
    if (m.updated) parts.push(t('passwords.result.updated', { n: number(m.updated) }));
    if ((m.same || 0) + (m.kept || 0)) parts.push(t('passwords.result.same', { n: number((m.same || 0) + (m.kept || 0)) }));
    if (r.visits) parts.push(t('passwords.result.visits', { n: number(r.visits) }));
    if (r.pinned) parts.push(t('passwords.result.pinned', { n: number(r.pinned) }));
    $('pw-result-title').textContent = t('passwords.result.done');
    var more = [];
    if (r.locked) more.push(t('passwords.result.locked', { n: number(r.locked) }));
    if (r.failed) more.push(t('passwords.result.failed', { n: number(r.failed) }));
    if (r.from === 'csv') more.push(t('passwords.import.delete_file'));
    $('pw-result-text').textContent = parts.join(' · ') + (more.length ? '. ' + more.join(' ') : '');
  }

  function renderPasskeys() {
    var keys = (state.passwords || {}).passkeys;
    var part = $('pw-passkeys-part');
    part.hidden = !keys || !keys.length;
    var list = $('pw-passkeys');
    list.textContent = '';
    (keys || []).forEach(function (k) {
      var r = document.createElement('div');
      r.className = 'row';
      var text = document.createElement('span');
      text.className = 'text';
      var site = document.createElement('span');
      site.textContent = k.site;
      var who = document.createElement('span');
      who.className = 'hint';
      who.textContent = k.display && k.display !== k.user ? k.display + ' · ' + k.user : k.user;
      text.append(site, who);
      r.append(text);
      if (k.removable) {
        var b = document.createElement('button');
        b.type = 'button';
        b.className = 'btn small';
        b.textContent = t('passwords.delete');
        b.addEventListener('click', function () {
          passkeyToGo = k;
          $('pw-passkey-title').textContent = t('passwords.passkey.remove', { site: k.site });
          open($('pw-passkey-sheet'));
        });
        r.append(b);
      }
      list.append(r);
    });
  }

  function renderNever() {
    var never = (state.passwords || {}).never || [];
    $('pw-never-part').hidden = !never.length;
    var list = $('pw-never');
    list.textContent = '';
    never.forEach(function (origin) {
      var r = document.createElement('div');
      r.className = 'row';
      var name = document.createElement('span');
      name.textContent = origin.replace(/^https:\/\//, '');
      var b = document.createElement('button');
      b.type = 'button';
      b.className = 'btn small';
      b.textContent = t('passwords.never.remove');
      b.addEventListener('click', function () { post({ t: 'passwords.never', origin: origin }); });
      r.append(name, b);
      list.append(r);
    });
  }

  function renderSources() {
    var data = state.passwords || {};
    var list = $('pw-sources');
    var sources = data.sources;
    $('pw-looking').hidden = !data.looking;
    $('pw-no-sources').hidden = data.looking || !sources || sources.length > 0;
    list.hidden = !sources || !sources.length;
    // Ticks the person changed stay as they are.
    var ticks = {};
    list.querySelectorAll('input[type=checkbox]').forEach(function (box) { ticks[box.dataset.key] = box.checked; });
    list.textContent = '';
    (sources || []).forEach(function (s) {
      var r = document.createElement('div');
      r.className = 'row pw-source';
      var tile = document.createElement('span');
      tile.className = 'browser b-' + s.browser;
      tile.textContent = s.name.replace(/^(Google|Microsoft|Mozilla) /, '').charAt(0);
      var text = document.createElement('span');
      text.className = 'text';
      var name = document.createElement('span');
      name.textContent = s.profile ? s.name + ' · ' + s.profile : s.name;
      var what = document.createElement('span');
      what.className = 'hint';
      var bits = [];
      if (s.bookmarks) bits.push(t('passwords.import.n_bookmarks', { n: number(s.bookmarks) }));
      if (s.passwords) bits.push(t('passwords.import.n_passwords', { n: number(s.passwords) }));
      if (s.history) bits.push(t('passwords.import.n_history', { n: number(s.history) }));
      what.textContent = bits.join(' · ');
      text.append(name, what);
      var follow = data.follow || {};
      if (follow.on && follow.from === s.id) {
        var on = document.createElement('span');
        on.className = 'hint following';
        on.textContent = t('follow.badge');
        text.append(on);
      }
      if (s.locked) {
        var lock = document.createElement('span');
        lock.className = 'hint lock';
        lock.textContent = s.lock === 'primary-password'
          ? t('passwords.import.locked.firefox')
          : (s.locked >= s.passwords ? t('passwords.import.locked.all', { browser: s.name }) : t('passwords.import.locked.some', { n: number(s.locked), browser: s.name }));
        text.append(lock);
      }
      var picks = document.createElement('span');
      picks.className = 'picks';
      var pick = function (key, label, on, enabled) {
        var l = document.createElement('label');
        l.className = 'pick';
        var box = document.createElement('input');
        box.type = 'checkbox';
        box.className = 'tick';
        box.dataset.key = s.id + ' ' + key;
        box.checked = ticks[box.dataset.key] != null ? ticks[box.dataset.key] : on;
        box.disabled = !enabled;
        var span = document.createElement('span');
        span.textContent = label;
        l.append(box, span);
        return l;
      };
      var openable = s.passwords - (s.locked || 0) > 0;
      picks.append(
        pick('passwords', t('passwords.import.what.passwords'), openable, openable),
        pick('bookmarks', t('passwords.import.what.bookmarks'), s.bookmarks > 0, s.bookmarks > 0),
        pick('history', t('passwords.import.what.history'), s.history > 0, s.history > 0)
      );
      var go = document.createElement('button');
      go.type = 'button';
      go.className = 'btn small primary';
      var taking = data.taking === s.id;
      go.disabled = !!data.taking;
      go.textContent = taking ? t('passwords.import.taking') : t('passwords.import.go');
      go.addEventListener('click', function () {
        var boxes = picks.querySelectorAll('input');
        post({ t: 'passwords.take', id: s.id, passwords: boxes[0].checked, bookmarks: boxes[1].checked, history: boxes[2].checked });
      });
      r.append(tile, text, picks, go);
      list.append(r);
    });
  }

  // Every start, from the browser chosen (D-113).
  function sourceName(s) { return s.profile ? s.name + ' · ' + s.profile : s.name; }
  function renderFollow() {
    var data = state.passwords || {};
    var follow = data.follow || {};
    var sources = (data.sources || []).slice().sort(function (a, b) { return (b.used || 0) - (a.used || 0); });
    $('pw-follow-part').hidden = !sources.length && !follow.on;
    var select = $('pw-follow-from');
    select.setAttribute('aria-label', t('follow.from'));
    select.textContent = '';
    sources.forEach(function (s) {
      var o = document.createElement('option');
      o.value = s.id;
      o.textContent = sourceName(s);
      select.append(o);
    });
    var followed = sources.filter(function (s) { return s.id === follow.from; })[0];
    if (follow.from && !followed) {
      // Followed, though the list does not have it (not looked for yet).
      var o = document.createElement('option');
      o.value = follow.from;
      o.textContent = follow.from.split('/')[0];
      select.append(o);
    }
    if (follow.from) select.value = follow.from;
    select.hidden = sources.length < 2;
    $('pw-follow').checked = !!follow.on;
    var browser = followed ? followed.name : (follow.from ? follow.from.split('/')[0] : t('follow.latest'));
    var hint;
    var r = follow.report;
    if (!follow.on) hint = t('follow.hint.off');
    else if (follow.looking) hint = t('follow.looking', { browser: browser });
    else if (r && r.gone) hint = t('follow.gone', { browser: browser });
    else {
      hint = t('follow.hint.on', { browser: browser });
      if (r && r.at) {
        var got = [];
        if (r.passwords) got.push(t('passwords.import.n_passwords', { n: number(r.passwords) }));
        if (r.pinned) got.push(t('passwords.import.n_bookmarks', { n: number(r.pinned) }));
        if (r.visits) got.push(t('passwords.import.n_history', { n: number(r.visits) }));
        var at = new Intl.DateTimeFormat(state.lang, { timeStyle: 'short' }).format(new Date(r.at * 1000));
        hint += ' ' + (got.length ? t('follow.last', { time: at, what: got.join(' · ') }) : t('follow.last.nothing', { time: at }));
      }
    }
    $('pw-follow-hint').textContent = hint;
  }

  function render() {
    renderNotice();
    renderResult();
    renderList();
    renderPasskeys();
    renderNever();
    renderSources();
    renderFollow();
    var data = state.passwords || {};
    var ready = data.state === 'ready';
    ['pw-import', 'pw-add', 'pw-export'].forEach(function (id) { $(id).disabled = !ready; });
    $('pw-export-part').hidden = data.state === 'incognito';
    if (justRemoved && data.undo) say(t('passwords.removed', { site: data.undo }), true);
    justRemoved = false;
    // The sheet shows the sign-in as it is now.
    if (editing != null && $('pw-sheet').open) {
      var item = (data.items || []).filter(function (i) { return i.id === editing; })[0];
      if (!item) close($('pw-sheet'));
    }
  }

  // ----- the sheets -----

  function open(dialog) {
    if (dialog.open) return;
    dialog.showModal();
    dialog.classList.remove('leaving');
  }
  function close(dialog) {
    if (!dialog.open) return;
    var done = function () { dialog.classList.remove('leaving'); dialog.close(); };
    if (document.documentElement.dataset.reduceMotion || matchMedia('(prefers-reduced-motion: reduce)').matches) { done(); return; }
    dialog.classList.add('leaving');
    setTimeout(done, 140);
  }

  function when(seconds) {
    return new Intl.DateTimeFormat(state.lang, { dateStyle: 'medium' }).format(new Date(seconds * 1000));
  }

  function openSheet(item) {
    editing = item ? item.id : null;
    $('pw-sheet-title').textContent = item ? item.host.replace(/^www\./, '') : t('passwords.add.title');
    $('pw-url-field').hidden = !!item;
    $('pw-site-line').hidden = !item;
    $('pw-url').value = '';
    $('pw-user').value = item ? item.user : '';
    var pass = $('pw-pass');
    var s = item && shown[item.id];
    pass.value = s ? s.pass : '';
    pass.type = s ? 'text' : 'password';
    pass.placeholder = item && !s ? dots(item.length) + '  ' + t('passwords.field.pass.kept') : '';
    $('pw-pass-copy').hidden = !item;
    $('pw-user-copy').hidden = !item;
    $('pw-delete').hidden = !item;
    $('pw-note').value = item ? item.note : '';
    $('pw-sheet-error').hidden = true;
    var dates = [];
    if (item && item.created) dates.push(t('passwords.saved_on', { date: when(item.created) }));
    if (item && item.used) dates.push(t('passwords.used_on', { date: when(item.used) }));
    $('pw-dates').textContent = dates.join(' · ');
    if (item) {
      var iconBox = $('pw-site-icon');
      iconBox.replaceWith(Object.assign(favicon(item), { id: 'pw-site-icon' }));
      $('pw-site-name').textContent = item.origin;
    }
    open($('pw-sheet'));
    (item ? $('pw-user') : $('pw-url')).focus();
  }

  function saveSheet() {
    var message = { t: 'passwords.save', user: $('pw-user').value, note: $('pw-note').value };
    var pass = $('pw-pass').value;
    if (editing != null) {
      message.id = editing;
      // Left as it was (empty, or the saved one shown): kept as it is.
      var same = pass === '' || (shown[editing] && pass === shown[editing].pass);
      if (!same) message.pass = pass;
    } else {
      message.url = $('pw-url').value.trim();
      message.pass = pass;
      if (!message.url || !pass) {
        $('pw-sheet-error').textContent = t(!message.url ? 'passwords.error.site' : 'passwords.error.pass');
        $('pw-sheet-error').hidden = false;
        return;
      }
    }
    post(message);
  }

  // ----- what the app says -----

  window.__skanproPw = function (e) {
    if (!state) return;
    switch (e.kind) {
      case 'shown':
        forget(e.id);
        shown[e.id] = { pass: e.pass, timer: setTimeout(function () { forget(e.id); renderList(); if (editing === e.id && $('pw-sheet').open) { $('pw-pass').value = ''; $('pw-pass').type = 'password'; } }, SHOW_FOR) };
        if (editing === e.id && $('pw-sheet').open) {
          $('pw-pass').value = e.pass;
          $('pw-pass').type = 'text';
          $('pw-pass').placeholder = '';
        }
        renderList();
        break;
      case 'copied':
        say(t(e.what === 'user' ? 'passwords.copied_user' : 'passwords.copied_pass'));
        break;
      case 'locked':
        if (e.why === 'no-hello') {
          $('pw-notice').dataset.kind = 'no-hello';
          renderNotice();
        } else {
          say(t('passwords.locked'));
        }
        break;
      case 'saved':
        close($('pw-sheet'));
        say(t('passwords.saved'));
        break;
      case 'not-saved':
        $('pw-sheet-error').textContent = t('passwords.error.site');
        $('pw-sheet-error').hidden = false;
        break;
      case 'exported':
        say(t('passwords.exported', { path: e.path }));
        break;
      case 'not-exported':
        say(t('passwords.not_exported'));
        break;
    }
  };

  // ----- once -----

  function bind() {
    $('pw-q').addEventListener('input', renderList);
    $('pw-add').addEventListener('click', function () { openSheet(null); });
    $('pw-import').addEventListener('click', function () {
      open($('pw-import-sheet'));
      if (!state.passwords.sources && !state.passwords.looking) post({ t: 'passwords.scan' });
    });
    $('pw-empty-import').addEventListener('click', function () { $('pw-import').click(); });
    $('pw-import-close').addEventListener('click', function () { close($('pw-import-sheet')); });
    $('pw-follow').addEventListener('change', function () {
      var select = $('pw-follow-from');
      post({ t: 'passwords.follow', id: this.checked ? (select.value || '') : '' });
    });
    $('pw-follow-from').addEventListener('change', function () {
      if ($('pw-follow').checked) post({ t: 'passwords.follow', id: this.value });
    });
    $('pw-export').addEventListener('click', function () { post({ t: 'passwords.export' }); });
    $('pw-result-close').addEventListener('click', function () { post({ t: 'passwords.result.clear' }); });
    $('pw-notice-act').addEventListener('click', function () {
      var kind = $('pw-notice').dataset.kind;
      if (kind === 'unreadable') post({ t: 'passwords.fresh' });
      else if (kind === 'no-hello') { post({ t: 'passwords.hello' }); $('pw-notice').dataset.kind = ''; renderNotice(); }
    });
    $('toast-undo').addEventListener('click', function () {
      post({ t: 'passwords.undo' });
      $('toast').hidden = true;
    });
    // A row: its own buttons, or the row itself for the sheet.
    $('pw-list').addEventListener('click', function (e) {
      var r = e.target.closest('.pw-row');
      if (!r) return;
      var id = Number(r.dataset.id);
      var item = state.passwords.items.filter(function (i) { return i.id === id; })[0];
      if (!item) return;
      var b = e.target.closest('button');
      if (b && b.dataset.act === 'reveal') {
        if (shown[id]) { forget(id); renderList(); } else post({ t: 'passwords.reveal', id: id });
      } else if (b && b.dataset.act === 'copy') {
        post({ t: 'passwords.copy', id: id, what: 'pass' });
      } else if (!b) {
        openSheet(item);
      }
    });
    $('pw-list').addEventListener('keydown', function (e) {
      if ((e.key === 'Enter' || e.key === ' ') && e.target.classList.contains('pw-row')) { e.preventDefault(); e.target.click(); }
    });
    $('pw-form').addEventListener('submit', function (e) { e.preventDefault(); saveSheet(); });
    $('pw-cancel').addEventListener('click', function () { close($('pw-sheet')); });
    $('pw-delete').addEventListener('click', function () {
      if (editing == null) return;
      justRemoved = true;
      forget(editing);
      post({ t: 'passwords.remove', id: editing });
      close($('pw-sheet'));
    });
    $('pw-pass-show').addEventListener('click', function () {
      var pass = $('pw-pass');
      if (pass.type === 'text') { pass.type = 'password'; return; }
      // Typed here: shown at once. Saved: Windows asks first.
      if (pass.value !== '' || editing == null) { pass.type = 'text'; return; }
      post({ t: 'passwords.reveal', id: editing });
    });
    $('pw-pass-copy').addEventListener('click', function () { if (editing != null) post({ t: 'passwords.copy', id: editing, what: 'pass' }); });
    $('pw-user-copy').addEventListener('click', function () { if (editing != null) post({ t: 'passwords.copy', id: editing, what: 'user' }); });
    $('pw-passkey-cancel').addEventListener('click', function () { close($('pw-passkey-sheet')); });
    $('pw-passkey-go').addEventListener('click', function () {
      if (passkeyToGo) post({ t: 'passwords.passkey.remove', id: passkeyToGo.id });
      passkeyToGo = null;
      close($('pw-passkey-sheet'));
    });
    // A file of passwords, read here and handed to the app as text.
    $('pw-csv').addEventListener('change', function () {
      var file = this.files && this.files[0];
      this.value = '';
      if (!file) return;
      if (file.size > 8 * 1024 * 1024) { say(t('passwords.result.not_passwords')); return; }
      file.text().then(function (text) { post({ t: 'passwords.csv', text: text }); close($('pw-import-sheet')); });
    });
    // A press outside a sheet closes it.
    document.querySelectorAll('dialog.sheet').forEach(function (d) {
      d.addEventListener('click', function (e) { if (e.target === d) close(d); });
      d.addEventListener('cancel', function (e) { e.preventDefault(); close(d); });
    });
    // A password shown goes when the page is left out of sight.
    document.addEventListener('visibilitychange', function () {
      if (document.hidden) { Object.keys(shown).forEach(forget); renderList(); }
    });
  }

  var bound = false;
  window.__skanproRender = function (data, translate, send) {
    state = data;
    t = translate;
    post = send;
    var first = !bound;
    if (!bound) { bound = true; bind(); }
    render();
    // Sent here from the settings (D-113): the import sheet, open.
    if (first && location.hash === '#import' && data.passwords && data.passwords.state === 'ready') $('pw-import').click();
  };
})();
