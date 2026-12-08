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
    ['bg', 'surface', 'ink', 'ink2', 'ink3', 'hairline', 'hover', 'accent'].forEach(function (name) {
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
    document.getElementById('search-text').textContent = t('address.placeholder', { engine: engine ? engine.name : 'Google' });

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
    document.getElementById('empty').hidden = state.sites.length > 0;
    var blocked = state.blocked || 0;
    document.getElementById('status').textContent =
      blocked > 0 ? t('newtab.blocked', { n: new Intl.NumberFormat(state.lang).format(blocked) }) : '';
  };

  // A tile taken off: it shrinks away, the app forgets it and boots the
  // page again; "Undo" puts it back for as long as the note shows.
  var toastTimer = 0;
  var undoSite = null;
  function removeSite(cell, site) {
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

  // The logo's eyes look where the pointer is, and blink when the logo is
  // pressed. A small spring moves them; nothing runs while they are still.
  function bindEyes() {
    var svg = document.getElementById('mascot');
    var pupils = svg.querySelectorAll('.pupil');
    var REACH_X = 36, REACH_Y = 26;
    var target = [0, 0], at = [0, 0], speed = [0, 0];
    var lid = 1, lidSpeed = 0, lidTarget = 1;
    var running = false, last = 0, away = 0;

    function draw() {
      var transform = 'translate(' + at[0].toFixed(2) + 'px,' + at[1].toFixed(2) + 'px) scale(1,' + lid.toFixed(3) + ')';
      pupils.forEach(function (p) { p.style.transform = transform; });
    }
    function step(now) {
      var dt = Math.min(0.034, last ? (now - last) / 1000 : 0.016);
      last = now;
      var still = true;
      for (var i = 0; i < 2; i++) {
        speed[i] += (170 * (target[i] - at[i]) - 17 * speed[i]) * dt;
        at[i] += speed[i] * dt;
        if (Math.abs(target[i] - at[i]) > 0.05 || Math.abs(speed[i]) > 0.05) still = false;
      }
      lidSpeed += (900 * (lidTarget - lid) - 38 * lidSpeed) * dt;
      lid += lidSpeed * dt;
      if (Math.abs(lidTarget - lid) > 0.002 || Math.abs(lidSpeed) > 0.01) still = false;
      draw();
      if (still) { running = false; last = 0; return; }
      requestAnimationFrame(step);
    }
    function go() {
      if (!running) { running = true; requestAnimationFrame(step); }
    }
    function look(x, y) {
      if (reduced()) return;
      var r = svg.getBoundingClientRect();
      var dx = x - (r.left + r.width / 2), dy = y - (r.top + r.height * 0.44);
      var d = Math.sqrt(dx * dx + dy * dy) || 1;
      // Full reach about two logos away; less when the pointer is close.
      var reach = Math.min(1, d / (r.width * 1.6));
      target = [dx / d * reach * REACH_X, dy / d * reach * REACH_Y];
      go();
    }
    addEventListener('pointermove', function (e) {
      clearTimeout(away);
      look(e.clientX, e.clientY);
    }, { passive: true });
    // When the pointer leaves the page the eyes keep looking that way for a
    // moment, then come back.
    document.documentElement.addEventListener('pointerleave', function () {
      clearTimeout(away);
      away = setTimeout(function () { target = [0, 0]; go(); }, 2500);
    });
    svg.addEventListener('pointerdown', function () {
      if (reduced()) return;
      lidTarget = 0.12;
      go();
      setTimeout(function () { lidTarget = 1; go(); }, 110);
    });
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

    document.querySelectorAll('[data-setting]').forEach(function (el) {
      var value = get(s, el.dataset.setting);
      if (el.classList.contains('seg')) {
        el.querySelectorAll('input').forEach(function (input) { input.checked = input.value === String(value); });
      } else if (el.type === 'checkbox') {
        el.checked = !!value;
      }
    });
    document.querySelectorAll('[data-needs]').forEach(function (el) { el.hidden = !state.features[el.dataset.needs]; });
    document.getElementById('version').textContent = t('settings.about.version', { v: state.version });
    if (state.features.shield && state.shield) renderShield();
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
      button.className = 'small';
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

  function bindSettings() {
    document.getElementById('shield-update').addEventListener('click', function (e) {
      // Until the app answers by booting the page again.
      e.target.disabled = true;
      e.target.textContent = t('settings.shield.updating');
      post({ t: 'shield.update' });
    });
    document.getElementById('shield-log-clear').addEventListener('click', function () { post({ t: 'shield.log.clear' }); });
    document.addEventListener('change', function (e) {
      var el = e.target;
      if (el.dataset.group) {
        post({ t: 'shield.group', id: el.dataset.group, on: el.checked });
        return;
      }
      var holder = el.closest('[data-setting]');
      if (!holder) return;
      var value;
      if (el.type === 'checkbox') value = el.checked;
      else if (el.type === 'radio') value = el.value;
      else value = el.dataset.number !== undefined ? Number(el.value) : el.value;
      if (el.type === 'radio') {
        var chip = el.nextElementSibling;
        chip.classList.remove('pop');
        void chip.offsetWidth;
        chip.classList.add('pop');
      }
      post({ t: 'settings.set', key: holder.dataset.setting, value: value });
    });
  }

  // The new tab page's search box is a stand-in for the address bar, the
  // one place to type: a press on it puts the caret there, and a key
  // pressed anywhere on the page is handed to it.
  function bindNewTab() {
    document.getElementById('search').addEventListener('click', function () { post({ t: 'page.focus_address' }); });
    document.getElementById('toast-undo').addEventListener('click', function () {
      if (undoSite) post({ t: 'newtab.show', site: undoSite });
      undoSite = null;
      clearTimeout(toastTimer);
      document.getElementById('toast').hidden = true;
    });
    addEventListener('keydown', function (e) {
      if (e.ctrlKey || e.metaKey || e.altKey || e.isComposing) return;
      if (e.key.length === 1 && e.key !== ' ') {
        e.preventDefault();
        post({ t: 'page.type', text: e.key });
      }
    });
    bindEyes();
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
    if (render[page]) render[page]();
    root.dataset.ready = '1';
    if (!shown) { shown = true; showPart(); }
  };

  // The task manager: the app measures, the page asks again every two
  // seconds while it is in sight.
  if (page === 'tasks') {
    var mb = function (bytes) {
      return new Intl.NumberFormat(state ? state.lang : 'vi', { maximumFractionDigits: bytes < 100 * 1048576 ? 1 : 0 }).format(bytes / 1048576) + ' MB';
    };
    window.__skanproTasks = function (data) {
      if (!state) return;
      document.getElementById('tasks-memory').textContent = data.measured ? t('tasks.total_memory', { n: mb(data.memory) }) : '';
      document.getElementById('tasks-cpu').textContent = data.measured ? t('tasks.total_cpu', { n: data.cpu.toFixed(1) }) : '';
      document.getElementById('tasks-none').hidden = data.measured;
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
        cpu.textContent = row.cpu == null ? '…' : row.cpu.toFixed(1) + ' %';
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
  if (page === 'newtab') bindNewTab();
  addEventListener('contextmenu', function (e) { e.preventDefault(); });
  post({ t: 'page.hello', page: page });
  // If the app never answers, show the page rather than nothing.
  setTimeout(function () { root.dataset.ready = '1'; }, 500);
})();
