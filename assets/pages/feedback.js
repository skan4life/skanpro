// The feedback corner (skanpro://feedback, D-190). pages.js boots it like
// every page of ours and hands its data here; the app keeps the pictures
// (made smaller and written again, so nothing hidden in a photo goes) and
// sends the form, and answers through window.__skanproFeedback. What is
// written stays in this page until it has gone.
(function () {
  'use strict';
  var state = null, t = null, post = null;
  var $ = function (id) { return document.getElementById(id); };
  var root = document.documentElement;
  var MOST_SOURCE = 16 * 1024 * 1024;
  // Pictures shown so far, so that only a new one pops in.
  var seen = {};
  var sending = false;
  var toastTimer = 0;

  function reduced() {
    return root.dataset.reduceMotion === '1' || matchMedia('(prefers-reduced-motion: reduce)').matches;
  }

  function data() {
    return (state && state.feedback) || { pictures: [], shot: null, making: 0, sending: false, system: '', most: { text: 5000, pictures: 4 } };
  }

  // ----- drawing -----

  function render() {
    var d = data();
    var list = $('fb-pictures');
    var add = $('fb-add');
    var keep = {};
    d.pictures.forEach(function (p) { keep[p.id] = true; });
    list.querySelectorAll('.fb-pic').forEach(function (tile) {
      if (!keep[tile.dataset.id] && !tile.classList.contains('leaving')) tile.remove();
    });
    // Pictures, in order, before the add button. A tile already in its
    // place is not moved: a moved one would pop in again.
    var cursor = list.firstElementChild;
    d.pictures.forEach(function (p) {
      var tile = list.querySelector('.fb-pic[data-id="' + p.id + '"]');
      if (!tile) {
        tile = document.createElement('div');
        tile.className = 'fb-pic' + (seen[p.id] ? '' : ' arriving');
        tile.dataset.id = p.id;
        tile.addEventListener('animationend', function () { tile.classList.remove('arriving'); });
        var img = document.createElement('img');
        img.alt = '';
        img.src = p.thumb;
        var x = document.createElement('button');
        x.type = 'button';
        x.className = 'fb-pic-x';
        x.title = t('feedback.remove');
        x.setAttribute('aria-label', x.title);
        x.innerHTML = '<svg viewBox="0 0 10 10" aria-hidden="true"><path d="M2 2l6 6M8 2l-6 6"/></svg>';
        x.addEventListener('click', function () { removePicture(tile, p.id); });
        tile.append(img, x);
        seen[p.id] = true;
      }
      tile.title = p.w + ' × ' + p.h + ' · ' + p.kb + ' KB';
      while (cursor && cursor.classList.contains('leaving')) cursor = cursor.nextElementSibling;
      if (tile === cursor) cursor = cursor.nextElementSibling;
      else list.insertBefore(tile, cursor);
    });
    // Pictures being made ready.
    var waiting = list.querySelectorAll('.fb-pic-wait');
    for (var i = waiting.length; i < d.making; i++) {
      var w = document.createElement('div');
      w.className = 'fb-pic-wait';
      list.insertBefore(w, add);
    }
    // The add button stays last.
    if (list.lastElementChild !== add) list.append(add);
    for (var j = d.making; j < waiting.length; j++) waiting[j].remove();
    var room = d.pictures.length + d.making < d.most.pictures;
    add.hidden = !room;

    var offer = $('fb-offer');
    var showOffer = !!d.shot && room;
    if (showOffer) {
      $('fb-offer-img').src = d.shot.thumb;
      $('fb-offer-site').textContent = d.shot.site;
    }
    if (offer.hidden === showOffer) {
      offer.hidden = !showOffer;
      offer.classList.remove('taken', 'arriving');
      if (showOffer) {
        void offer.offsetWidth;
        offer.classList.add('arriving');
      }
    }

    $('fb-system-line').textContent = d.system;
    $('fb-system-line').classList.toggle('off', !$('fb-system').checked);
    setSending(d.sending);
    count();
  }

  function setSending(on) {
    sending = on;
    $('fb-send').disabled = on;
    $('fb-card').classList.toggle('sending', on);
    $('fb-send-text').textContent = t(on ? 'feedback.sending' : 'feedback.send');
    if (on) status('');
  }

  function count() {
    var n = $('fb-text').value.length, most = data().most.text;
    $('fb-count').textContent = n > most * 0.8 ? t('feedback.count', { n: n, most: most }) : '';
  }

  function status(text, bad) {
    var s = $('fb-status');
    s.textContent = text;
    s.classList.toggle('bad', !!bad);
  }

  function toast(text) {
    var box = $('fb-toast');
    box.textContent = text;
    box.hidden = false;
    box.style.animation = 'none';
    void box.offsetWidth;
    box.style.animation = '';
    clearTimeout(toastTimer);
    toastTimer = setTimeout(function () { box.hidden = true; }, 3200);
  }

  // The card gives a little shake: there is nothing to send yet.
  function nudge() {
    var card = $('fb-card');
    if (!reduced()) {
      card.classList.remove('nudge');
      void card.offsetWidth;
      card.classList.add('nudge');
    }
    status(t('feedback.empty'), true);
    $('fb-text').focus();
  }

  // ----- pictures -----

  function room() {
    var d = data();
    return d.most.pictures - d.pictures.length - d.making;
  }

  function addFiles(files) {
    var list = Array.prototype.filter.call(files || [], function (f) { return /^image\//.test(f.type); });
    if (!list.length) return;
    if (room() <= 0) { toast(t('feedback.refused.full')); return; }
    if (list.length > room()) toast(t('feedback.refused.full'));
    list.slice(0, room()).forEach(function (file) {
      if (file.size > MOST_SOURCE) { toast(t('feedback.refused.too_big')); return; }
      var reader = new FileReader();
      reader.onload = function () { post({ t: 'feedback.add', data: String(reader.result) }); };
      reader.readAsDataURL(file);
      look(0.15, 0.9);
    });
  }

  function removePicture(tile, id) {
    tile.classList.add('leaving');
    setTimeout(function () { tile.remove(); post({ t: 'feedback.remove', id: id }); }, reduced() ? 0 : 160);
  }

  // ----- sending -----

  function send() {
    if (sending) return;
    var words = $('fb-text').value.trim();
    if (!words && !data().pictures.length) { nudge(); return; }
    setSending(true);
    hop();
    post({ t: 'feedback.send', message: words, contact: $('fb-contact').value.trim(), system: $('fb-system').checked });
  }

  function answered(e) {
    if (e.t === 'sent') {
      setSending(false);
      $('fb-text').value = '';
      seen = {};
      count();
      $('fb-done-text').textContent = t(e.queued ? 'feedback.done.queued' : 'feedback.done.delivered');
      $('fb-card').hidden = true;
      document.querySelector('.fb-more').hidden = true;
      document.querySelector('.fb-note').hidden = true;
      $('fb-done').hidden = false;
      hop();
      $('fb-again').focus({ preventScroll: true });
    } else if (e.t === 'failed') {
      setSending(false);
      status(t('feedback.failed.' + e.why), true);
    } else if (e.t === 'refused') {
      toast(t('feedback.refused.' + e.why));
    }
  }

  function again() {
    $('fb-done').hidden = true;
    $('fb-card').hidden = false;
    document.querySelector('.fb-more').hidden = false;
    document.querySelector('.fb-note').hidden = false;
    status('');
    $('fb-text').focus();
  }

  // ----- the eyes -----
  // The pupils look at the words as they are written (along the line, and
  // down the box), at a picture being added, and at the pointer; the logo
  // hops when something goes. Only CSS moves them, and only on a change.

  var pupils = null;
  function look(x, y) {
    if (!pupils || reduced()) return;
    var X = Math.max(-1, Math.min(1, x)) * 34, Y = Math.max(-1, Math.min(1, y)) * 24;
    pupils.forEach(function (p) { p.style.transform = 'translate(' + X + 'px,' + Y + 'px)'; });
  }

  function lookAtWriting() {
    var box = $('fb-text');
    var before = box.value.slice(0, box.selectionStart);
    var line = before.slice(before.lastIndexOf('\n') + 1).length;
    var lines = before.split('\n').length;
    look(-0.7 + Math.min(1.4, line / 45), 0.55 + Math.min(0.45, lines / 12));
  }

  function hop() {
    var eyes = $('fb-eyes');
    if (reduced()) return;
    eyes.classList.remove('hop');
    void eyes.getBoundingClientRect();
    eyes.classList.add('hop');
  }

  // ----- wiring -----

  function bind() {
    pupils = Array.prototype.slice.call(document.querySelectorAll('#fb-eyes .pupil'));
    var text = $('fb-text');
    text.addEventListener('input', function () { count(); lookAtWriting(); if ($('fb-status').classList.contains('bad')) status(''); });
    text.addEventListener('keyup', lookAtWriting);
    text.addEventListener('focus', lookAtWriting);
    text.addEventListener('blur', function () { look(0, 0); });
    text.addEventListener('keydown', function (e) {
      if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) { e.preventDefault(); send(); }
    });
    $('fb-send').addEventListener('click', send);
    $('fb-again').addEventListener('click', again);
    $('fb-add').addEventListener('click', function () { $('fb-file').click(); });
    $('fb-file').addEventListener('change', function (e) {
      addFiles(e.target.files);
      e.target.value = '';
      $('fb-text').focus({ preventScroll: true });
    });
    $('fb-offer-take').addEventListener('click', function () {
      var offer = $('fb-offer');
      offer.classList.add('taken');
      setTimeout(function () { post({ t: 'feedback.shot' }); }, reduced() ? 0 : 140);
      // Back to the words, where the caret was.
      $('fb-text').focus({ preventScroll: true });
    });
    $('fb-offer-skip').addEventListener('click', function () {
      $('fb-offer').hidden = true;
      post({ t: 'feedback.shot.skip' });
      $('fb-text').focus({ preventScroll: true });
    });
    $('fb-system').addEventListener('change', function () {
      $('fb-system-line').classList.toggle('off', !$('fb-system').checked);
    });

    // A picture pasted anywhere on the page (text pastes as usual).
    document.addEventListener('paste', function (e) {
      var files = e.clipboardData && e.clipboardData.files;
      if (files && files.length && Array.prototype.some.call(files, function (f) { return /^image\//.test(f.type); })) {
        e.preventDefault();
        addFiles(files);
      }
    });

    // Pictures dropped anywhere on the page.
    var zone = $('fb-dropzone'), depth = 0;
    var carriesFiles = function (e) { return e.dataTransfer && Array.prototype.indexOf.call(e.dataTransfer.types || [], 'Files') >= 0; };
    document.addEventListener('dragenter', function (e) {
      if (!carriesFiles(e)) return;
      e.preventDefault();
      if (depth++ === 0) zone.hidden = false;
    });
    document.addEventListener('dragover', function (e) {
      if (!carriesFiles(e)) return;
      e.preventDefault();
      e.dataTransfer.dropEffect = 'copy';
    });
    document.addEventListener('dragleave', function (e) {
      if (!carriesFiles(e)) return;
      if (--depth <= 0) { depth = 0; zone.hidden = true; }
    });
    document.addEventListener('drop', function (e) {
      if (!carriesFiles(e)) return;
      e.preventDefault();
      depth = 0;
      zone.hidden = true;
      addFiles(e.dataTransfer.files);
    });

    // The pupils follow the pointer when nothing is being written.
    var queued = false, px = 0, py = 0;
    document.addEventListener('pointermove', function (e) {
      if (document.activeElement === text) return;
      px = e.clientX; py = e.clientY;
      if (queued) return;
      queued = true;
      requestAnimationFrame(function () {
        queued = false;
        var r = $('fb-eyes').getBoundingClientRect();
        look((px - (r.left + r.width / 2)) / 360, (py - (r.top + r.height / 2)) / 260);
      });
    });
  }

  window.__skanproRender = function (s, words, send) {
    var first = !state;
    state = s;
    t = words;
    post = send;
    if (first) bind();
    render();
    if (first) {
      setTimeout(function () {
        $('fb-text').focus({ preventScroll: true });
        post({ t: 'feedback.ready' });
      }, 0);
    }
  };

  window.__skanproFeedback = function (e) {
    if (state) answered(e);
  };
})();
