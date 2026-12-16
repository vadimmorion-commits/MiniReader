import { el, icon } from './dom.js';

let active = null;

export function isSheetOpen() {
  return !!active;
}

export function closeSheet() {
  if (active) active.close();
}

export function openSheet({ title, content, wide = false, onClose }) {
  closeSheet();
  const opener = document.activeElement;

  const closeBtn = el('button', { class: 'icon-btn', type: 'button', 'aria-label': 'Закрыть', onClick: () => close() }, icon('x', 26));
  const sheet = el('section', { class: `sheet${wide ? ' sheet-wide' : ''}`, role: 'dialog', 'aria-modal': 'true', 'aria-label': title },
    el('header', { class: 'sheet-head' }, el('h2', {}, title), closeBtn),
    el('div', { class: 'sheet-body' }, content),
  );
  const backdrop = el('div', { class: 'sheet-backdrop' }, sheet);

  let closed = false;
  function close() {
    if (closed) return;
    closed = true;
    document.removeEventListener('keydown', onKey, true);
    backdrop.remove();
    if (active && active.backdrop === backdrop) active = null;
    if (onClose) onClose();
    if (opener && typeof opener.focus === 'function' && document.contains(opener)) {
      try { opener.focus({ preventScroll: true }); } catch { opener.focus(); }
    }
  }

  function onKey(e) {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      close();
      return;
    }
    if (e.key !== 'Tab') return;
    const focusables = [...sheet.querySelectorAll('button, [href], input, select, [tabindex]:not([tabindex="-1"])')]
      .filter((n) => !n.disabled && n.offsetParent !== null);
    if (!focusables.length) return;
    const first = focusables[0];
    const last = focusables[focusables.length - 1];
    if (e.shiftKey && document.activeElement === first) { e.preventDefault(); last.focus(); }
    else if (!e.shiftKey && document.activeElement === last) { e.preventDefault(); first.focus(); }
  }

  backdrop.addEventListener('pointerdown', (e) => { if (e.target === backdrop) close(); });
  document.addEventListener('keydown', onKey, true);
  document.body.append(backdrop);
  active = { backdrop, close, sheet };
  requestAnimationFrame(() => { try { closeBtn.focus({ preventScroll: true }); } catch { closeBtn.focus(); } });

  return { close, sheet, backdrop };
}
