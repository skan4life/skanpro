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

  render.newtab = function () {
    var grid = document.getElementById('sites');
    grid.textContent = '';
    state.sites.forEach(function (site) {
      var link = document.createElement('a');
      link.className = 'site';
      link.href = site.url;
      link.title = site.title || site.name;
      link.draggable = false;
      var tile = document.createElement('span');
      tile.className = 'tile';
      tile.style.setProperty('--tint', site.tint);
      tile.textContent = site.letter;
      var name = document.createElement('span');
      name.className = 'name';
      name.textContent = site.name;
      link.append(tile, name);
      grid.append(link);
    });
    var blocked = state.blocked || 0;
    document.getElementById('status').textContent =
      blocked > 0 ? t('newtab.blocked', { n: new Intl.NumberFormat(state.lang).format(blocked) }) : '';
  };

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
  };

  function bindSettings() {
    document.addEventListener('change', function (e) {
      var el = e.target;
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

  // The new tab page has no search box of its own: the address bar is the
  // one place to type. A key pressed while the page has the keyboard is
  // handed to it.
  function bindNewTab() {
    addEventListener('keydown', function (e) {
      if (e.ctrlKey || e.metaKey || e.altKey || e.isComposing) return;
      if (e.key.length === 1 && e.key !== ' ') {
        e.preventDefault();
        post({ t: 'page.type', text: e.key });
      }
    });
  }

  window.__skanproBoot = function (data) {
    state = data;
    applyTheme();
    applyStrings();
    if (render[page]) render[page]();
    root.dataset.ready = '1';
  };

  if (page === 'settings') bindSettings();
  if (page === 'newtab') bindNewTab();
  addEventListener('contextmenu', function (e) { e.preventDefault(); });
  post({ t: 'page.hello', page: page });
  // If the app never answers, show the page rather than nothing.
  setTimeout(function () { root.dataset.ready = '1'; }, 500);
})();
