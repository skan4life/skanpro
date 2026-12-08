// The mini player (DECISIONS.md D-063). The browser runs this in a page, in
// the page's own world, as a click in the page would run it: only then does
// the engine open its window for a video. It is handed what the browser
// asks: "open" (the person asked for the window), "auto" (the person is
// leaving the tab: only a video that plays with sound goes) or "close".
// The answer is one word: opened, closed, already, none, forbidden,
// unsupported, or "refused: " and the engine's reason.
(function (ask) {
  'use strict';
  // This document, and those of its frames that are of the same site.
  var documents = [];
  var gather = function (doc) {
    documents.push(doc);
    var frames = doc.querySelectorAll('iframe, frame');
    for (var i = 0; i < frames.length; i++) {
      var inner = null;
      try { inner = frames[i].contentDocument; } catch (e) { inner = null; }
      if (inner) gather(inner);
    }
  };
  gather(document);
  if (!document.pictureInPictureEnabled) return 'unsupported';
  var refused = function (e) { return 'refused: ' + (e && e.name ? e.name : String(e)); };

  var current = null;
  documents.forEach(function (doc) { current = current || doc.pictureInPictureElement; });
  if (ask === 'close') {
    if (!current) return 'none';
    return current.ownerDocument.exitPictureInPicture().then(function () { return 'closed'; }, refused);
  }
  if (current) return 'already';

  var plays = function (v) { return !v.paused && !v.ended && v.readyState > 2; };
  var sounds = function (v) { return !v.muted && v.volume > 0; };
  var area = function (v) {
    var r = v.getBoundingClientRect();
    return Math.max(r.width, 0) * Math.max(r.height, 0);
  };
  // One that plays comes first, then one that sounds, then the largest.
  var best = null, bestPlays = false, bestSounds = false, bestArea = -1;
  documents.forEach(function (doc) {
    var videos = doc.querySelectorAll('video');
    for (var i = 0; i < videos.length; i++) {
      var v = videos[i];
      // No picture: nothing to show in a window.
      if (!v.videoWidth) continue;
      // Leaving the tab, only what is being watched goes; a live stream
      // (a camera, a call) is not floated without being asked.
      if (ask === 'auto' && (!plays(v) || !sounds(v) || v.srcObject)) continue;
      var p = plays(v), s = sounds(v), a = area(v);
      var better = best === null ||
        (p !== bestPlays ? p : s !== bestSounds ? s : a > bestArea);
      if (better) { best = v; bestPlays = p; bestSounds = s; bestArea = a; }
    }
  });
  if (!best) return 'none';
  if (best.disablePictureInPicture) return 'forbidden';
  return best.requestPictureInPicture().then(function () { return 'opened'; }, refused);
})
