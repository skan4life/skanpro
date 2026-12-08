// A worker of shield.html: asks for something the filters block and tells
// its page how that went (blocked is Shield's answer; failed is no answer
// at all: shield.html says more).
fetch('/shield-blocked.json?worker=' + Date.now()).then(
  function (r) { postMessage(r.ok ? 'loaded' : r.status === 403 ? 'blocked' : 'http' + r.status); },
  function () { postMessage('failed'); });
