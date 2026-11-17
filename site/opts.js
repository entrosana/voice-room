// The "Options" drop-down above the people (owner, 2026-11-17: «make options as dropdown on top of
// namelist of users»). Folded, its line shows your settings, e.g. "48 kbit/s · Strong · 50%": read from
// the controls inside it, which app.js keeps up to date, so this file only watches them. Whether it was
// open is remembered on this device (voice.opts), like the other settings.
(function () {
  'use strict';
  const $ = (id) => document.getElementById(id);
  const box = $('opts');
  const sum = $('optsSum');
  if (!box || !sum) return;
  const store = {
    get(k) { try { return localStorage.getItem(k); } catch (_) { return null; } },
    set(k, v) { try { localStorage.setItem(k, v); } catch (_) { /* fine */ } },
  };

  function update() {
    const q = ($('qInfo').textContent || '').split(' for now')[0];   // "48 kbit/s", also while the link is weak
    const ns = document.querySelector('.seg button[data-ns][aria-checked="true"]');
    const vol = $('volRow').hidden ? '' : $('volNum').textContent;   // no volume where the browser can't set it (iPhone)
    const text = [q, ns ? ns.textContent : '', vol].filter(Boolean).join(' · ');
    if (sum.textContent !== text) sum.textContent = text;
  }

  // app.js changes the texts and the aria-checked of the buttons: follow those
  new MutationObserver(update).observe(box.querySelector('.opts-body'), {
    subtree: true, childList: true, characterData: true, attributes: true, attributeFilter: ['aria-checked', 'hidden'],
  });
  box.open = store.get('voice.opts') === 'open';
  box.addEventListener('toggle', () => store.set('voice.opts', box.open ? 'open' : 'closed'));
  update();
})();
