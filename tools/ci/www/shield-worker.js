// A worker of shield.html: asks for something the filters block and tells
// its page how that went.
fetch('/shield-blocked.json?worker=' + Date.now()).then(
  function (r) { postMessage(r.ok ? 'loaded' : 'blocked'); },
  function () { postMessage('blocked'); });
