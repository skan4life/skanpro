// Video downloads (DECISIONS.md D-120). The browser runs this in a page
// when the person asks to download its video, and only then. It gathers
// where the page's videos come from: the <video> elements, the addresses
// the page fetched (playlists, manifests), what the page says of its video
// (og:video, schema.org), and manifests written into its scripts. It
// downloads nothing and changes nothing. What it returns is untrusted: the
// browser checks every address it is given.
(function () {
  'use strict';
  var out = { title: '', page: location.href, ua: '', videos: [], urls: [], mpds: [], eme: false };
  try { out.title = String(document.title || '').slice(0, 300); } catch (e) {}
  // The engine's own user agent: the files are asked for as the page would.
  try { out.ua = String(navigator.userAgent || '').slice(0, 400); } catch (e) {}
  var seen = {};
  var add = function (url, how) {
    if (typeof url !== 'string' || url.length > 4096) return;
    try { url = new URL(url, location.href).href; } catch (e) { return; }
    if (!/^https?:/.test(url) || seen[url] || out.urls.length >= 60) return;
    seen[url] = true;
    out.urls.push({ url: url, how: how });
  };
  var media = /\.(m3u8|mpd)(?:[?#]|$)/i;
  var file = /\.(mp4|m4v|webm|mov|ogv)(?:[?#]|$)/i;
  // This document and its frames of the same site.
  var docs = [];
  var gather = function (doc) {
    docs.push(doc);
    var frames = doc.querySelectorAll('iframe, frame');
    for (var i = 0; i < frames.length && docs.length < 20; i++) {
      var inner = null;
      try { inner = frames[i].contentDocument; } catch (e) { inner = null; }
      if (inner) gather(inner);
    }
  };
  gather(document);
  docs.forEach(function (doc) {
    var videos = doc.querySelectorAll('video');
    for (var i = 0; i < videos.length && out.videos.length < 20; i++) {
      var v = videos[i];
      var r = v.getBoundingClientRect();
      var src = v.currentSrc || v.src || '';
      var sources = [];
      var list = v.querySelectorAll('source[src]');
      for (var j = 0; j < list.length && j < 8; j++) sources.push(list[j].src);
      var item = {
        src: src.slice(0, 4096), sources: sources,
        w: v.videoWidth || 0, h: v.videoHeight || 0,
        dur: isFinite(v.duration) ? v.duration : (v.duration === Infinity ? -1 : 0),
        eme: !!v.mediaKeys, stream: !!v.srcObject, playing: !v.paused && !v.ended,
        area: Math.round(Math.max(r.width, 0) * Math.max(r.height, 0))
      };
      if (item.eme) out.eme = true;
      out.videos.push(item);
      if (/^https?:/.test(src)) add(src, 'video');
      sources.forEach(function (s) { add(s, 'source'); });
    }
  });
  // What the page fetched (in this document; its frames' fetches are seen
  // by the browser itself).
  try {
    var entries = performance.getEntriesByType('resource');
    for (var k = entries.length - 1; k >= 0; k--) {
      var name = entries[k].name;
      if (media.test(name)) add(name, 'fetched');
      else if (entries[k].initiatorType === 'video' && file.test(name)) add(name, 'video');
    }
  } catch (e) {}
  // What the page says of its video.
  docs.forEach(function (doc) {
    var metas = doc.querySelectorAll('meta[property="og:video"], meta[property="og:video:url"], meta[property="og:video:secure_url"], meta[name="twitter:player:stream"], meta[itemprop="contentUrl"]');
    for (var i = 0; i < metas.length; i++) {
      var c = metas[i].getAttribute('content') || '';
      if (media.test(c) || file.test(c)) add(c, 'meta');
    }
  });
  // Addresses and manifests written into the page's scripts (sites that
  // build their player from data in the page). Read, never run.
  var budget = 8 << 20;
  // Text cut out of a JSON or JavaScript string, its escapes undone.
  var unescape = function (s) {
    try { return JSON.parse('"' + s + '"'); } catch (e) { return s.replace(/\\\//g, '/'); }
  };
  var urlInText = /https?:(?:\\?\/){2}[^"'\s<>\\]*(?:\\\/[^"'\s<>\\]*)*?\.(?:m3u8|mpd|mp4)(?:\?[^"'\s<>]*)?/gi;
  docs.forEach(function (doc) {
    var scripts = doc.querySelectorAll('script:not([src])');
    for (var i = 0; i < scripts.length && budget > 0; i++) {
      var text = scripts[i].textContent || '';
      if (text.length > budget) continue;
      budget -= text.length;
      if (text.indexOf('m3u8') < 0 && text.indexOf('mpd') < 0 && text.indexOf('MPD') < 0 && text.indexOf('mp4') < 0) continue;
      var m;
      urlInText.lastIndex = 0;
      while ((m = urlInText.exec(text)) && out.urls.length < 60) {
        var u = unescape(m[0]).replace(/\\u0026/g, '&');
        add(u, scripts[i].type === 'application/ld+json' ? 'meta' : 'script');
      }
      // A whole manifest in the page, as XML in a JSON string.
      var at = 0;
      while (out.mpds.length < 4) {
        var start = text.indexOf('<MPD', at), escaped = false;
        var alt = text.indexOf('\\u003CMPD', at);
        if (alt >= 0 && (start < 0 || alt < start)) { start = alt; escaped = true; }
        if (start < 0) break;
        var end = text.indexOf(escaped ? '\\u003C/MPD>' : '</MPD>', start);
        if (end < 0) break;
        end += escaped ? 11 : 6;
        var xml = text.slice(start, end);
        if (xml.length < (2 << 20)) out.mpds.push(escaped || xml.indexOf('\\"') >= 0 ? unescape(xml) : xml);
        at = end;
      }
    }
  });
  return out;
})()
