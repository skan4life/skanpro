// The page that sends a picture to Google Lens (D-089, crates/skanpro/src/lens.rs).
// It runs while the page is still being read, so the form it sends takes the
// page's place in the tab's history: Back goes to what was before, not here.
(function () {
  'use strict';
  var data = document.getElementById('picture');
  var form = document.getElementById('send');
  if (!data || !form) {
    // Nothing to send (the picture went once already): out of the way.
    location.replace('/newtab');
    return;
  }
  try {
    var text = atob(data.textContent.trim());
    var bytes = new Uint8Array(text.length);
    for (var i = 0; i < text.length; i++) bytes[i] = text.charCodeAt(i);
    data.textContent = '';
    var file = new File([bytes], data.getAttribute('data-name'), { type: data.getAttribute('data-type') });
    var list = new DataTransfer();
    list.items.add(file);
    form.elements.encoded_image.files = list.files;
    // How big the results will be shown, as Chrome tells Lens.
    form.action += '&vpw=' + Math.round(innerWidth) + '&vph=' + Math.round(innerHeight);
    form.submit();
  } catch (e) {
    location.replace('/newtab');
  }
})();
