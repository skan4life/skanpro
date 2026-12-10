// A pinned shortcut pressed while its own site is in front (D-200): the
// page's own link to the pinned page is pressed, as a click on it would
// be, instead of the browser loading the address afresh. A site that
// changes pages without loading them (YouTube) then shows the page
// at once, its scripts and pictures already there; any other site loads
// it as before. Called as (this)(address); says what came of it:
//   "followed"  the link is a plain one: the engine goes to its page;
//   "taken"     the page's own script took the click (it changes the page
//               itself; the app loads the address after all if nothing
//               happens, crates/skanpro/src/app/pins.rs);
//   "none"      no link to that very page that a person could press: the
//               app loads the address as before.
// Only a link that leads to that very page (same origin, path and query,
// no #part), opens in the same tab, saves nothing, and is shown. The page
// can only ever lead itself astray here, as it may at any time.
// Not on a site that fetches the whole next page from its server anyway
// and swaps it in (Turbo, Turbolinks, pjax: GitHub): nothing is saved
// there, and on GitHub its own way measured slower than a load (RESEARCH
// 19.2), so the address is loaded as before.
(function (address) {
  var want;
  try { want = new URL(address); } catch (e) { return 'none'; }
  if (want.origin !== location.origin || want.hash) return 'none';
  if (window.Turbo || window.Turbolinks || document.querySelector('turbo-frame, [data-pjax], [data-turbo-frame]')) return 'none';
  var links = document.links;
  for (var i = 0; i < links.length; i++) {
    var a = links[i];
    if (a.tagName !== 'A' || a.hasAttribute('download')) continue;
    var target = (a.getAttribute('target') || '').toLowerCase();
    if (target && target !== '_self' && target !== '_top') continue;
    var to;
    try { to = new URL(a.href); } catch (e) { continue; }
    if (to.origin !== want.origin || to.hash || to.search !== want.search || to.pathname !== want.pathname) continue;
    if (!a.getClientRects().length) continue;
    var click = new MouseEvent('click', { bubbles: true, cancelable: true, composed: true, view: window, button: 0, detail: 1 });
    return a.dispatchEvent(click) ? 'followed' : 'taken';
  }
  return 'none';
})
