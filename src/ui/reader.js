import { el, icon, toast } from './dom.js';
import { buildFlow } from './flow.js';
import { pageInfo, maxScroll, nextTarget, prevTarget, zoneAction, easeOutCubic, prefersReducedMotion, clamp } from '../core/paging.js';
import { getProgress, saveProgress, addBookmark } from '../store/library.js';
import { closeSheet, isSheetOpen } from './sheets.js';
import { openSettingsPanel, openTocPanel, openBookmarksPanel } from './panels.js';

const ANCHOR_PROBE = 3;   // px below the top edge where the visible line is sampled
const TURN_MS = 240;      // one page turn animation
const WHEEL_LOCK_MS = 320;

function parseKey(key, charOffset = 0) {
  const [c, b] = String(key).split(':');
  return { chapter: Number(c) || 0, block: b === 't' ? 't' : Number(b) || 0, charOffset: Math.max(0, Math.round(charOffset) || 0) };
}

function caretRangeAt(x, y) {
  if (typeof document.caretRangeFromPoint === 'function') {
    try { return document.caretRangeFromPoint(x, y); } catch { return null; }
  }
  if (typeof document.caretPositionFromPoint === 'function') {
    const pos = document.caretPositionFromPoint(x, y);
    if (!pos) return null;
    const range = document.createRange();
    range.setStart(pos.offsetNode, pos.offset);
    return range;
  }
  return null;
}

export class Reader {
  constructor({ host, book, settings, onChangeSettings, onBack }) {
    this.host = host;
    this.book = book;
    this.settings = settings;
    this.onChangeSettings = onChangeSettings;
    this.onBack = onBack;

    this.mounted = false;
    this.anchor = null;
    this.anim = null;
    this.raf = 0;
    this.hudRaf = 0;
    this.idleTimer = 0;
    this.saveTimer = 0;
    this.wheelLockUntil = 0;
    this.lastW = 0;
    this.lastH = 0;
    this.hintEl = null;

    this.handleScroll = this.handleScroll.bind(this);
    this.handleResize = this.handleResize.bind(this);
    this.handleKeyDown = this.handleKeyDown.bind(this);
    this.handleWheel = this.handleWheel.bind(this);
    this.handleClick = this.handleClick.bind(this);
    this.handleTouchStart = this.handleTouchStart.bind(this);
    this.handleHide = this.handleHide.bind(this);
    this.handleVisibility = this.handleVisibility.bind(this);
  }

  // ---------- DOM ----------

  buildDom() {
    const book = this.book;
    this.root = el('div', { class: 'reader', lang: book.language || 'ru' });

    this.top = el('header', { class: 'r-top' },
      el('button', { class: 'icon-btn', type: 'button', 'aria-label': 'К библиотеке', title: 'К библиотеке', onClick: () => this.exit() }, icon('chevronLeft', 28)),
      el('div', { class: 'r-titles' },
        el('h1', { class: 'r-title' }, book.title || 'Без названия'),
        el('p', { class: 'r-author' }, book.author || 'Автор не указан'),
      ),
      el('button', { class: 'icon-btn', type: 'button', 'aria-label': 'Добавить закладку здесь', title: 'Закладка', onClick: () => this.bookmarkHere() }, icon('bookmark', 24)),
      el('button', { class: 'icon-btn', type: 'button', 'aria-label': 'Оглавление и переход по книге', title: 'Оглавление', onClick: () => this.openToc() }, icon('list', 24)),
      el('button', { class: 'icon-btn', type: 'button', 'aria-label': 'Настройки чтения', title: 'Настройки', onClick: () => this.openSettings() }, icon('sliders', 24)),
    );

    this.flow = buildFlow(book);
    this.blockEls = Array.from(this.flow.querySelectorAll('[data-b]'));
    this.toc = [];
    this.blockEls.forEach((node, order) => {
      const isHeading = node.classList.contains('blk-h1') || node.classList.contains('blk-h2') || node.classList.contains('blk-h3') || node.dataset.b.endsWith(':t');
      if (!isHeading) return;
      const title = node.textContent.replace(/\s+/g, ' ').trim();
      if (title) this.toc.push({ ...parseKey(node.dataset.b), id: node.id, order, title });
    });

    this.viewport = el('div', { class: 'r-viewport', tabindex: '0', role: 'region', 'aria-label': 'Текст книги' }, this.flow);

    this.prevBtn = el('button', { class: 'r-nav r-prev', type: 'button', 'aria-label': 'Назад — предыдущая страница', title: 'Назад (пролистать обратно)', onClick: () => this.prev() },
      icon('chevronUp', 26), el('span', {}, 'Назад'));
    this.nextBtn = el('button', { class: 'r-nav r-next is-next', type: 'button', 'aria-label': 'Вперёд — следующая страница', title: 'Вперёд (следующая страница)', onClick: () => this.next() },
      el('span', {}, 'Вперёд'), icon('chevronDown', 26));
    this.pageEl = el('span', { class: 'r-progress-page' }, '1 / 1');
    this.pctEl = el('span', { class: 'r-progress-pct' }, '0%');
    this.progressLine = el('div', { class: 'r-progressline', 'aria-hidden': 'true' });
    this.progressBtn = el('button', { class: 'r-progress', type: 'button', title: 'Прогресс и оглавление', onClick: () => this.openToc() },
      this.pageEl, this.pctEl);
    this.bottom = el('footer', { class: 'r-bottom' }, this.progressLine, this.prevBtn, this.progressBtn, this.nextBtn);

    this.restoreBtn = el('button', { class: 'r-restore', type: 'button', 'aria-label': 'Показать панели', title: 'Показать панели', onClick: () => this.setPanels(true) }, icon('eye', 24));

    this.root.append(this.top, this.viewport, this.bottom, this.restoreBtn);
  }

  async mount() {
    this.buildDom();
    this.applyLayout();
    this.host.replaceChildren(this.root);

    await new Promise((r) => requestAnimationFrame(() => r()));
    try { await Promise.race([document.fonts.ready, new Promise((r) => setTimeout(r, 1200))]); } catch { /* fonts API unavailable */ }

    let saved = null;
    try { saved = await getProgress(this.book.id); } catch { /* storage unavailable: start from the top */ }

    if (saved && saved.anchor) {
      this.anchor = saved.anchor;
      if (!this.restoreScrollInstant(saved.anchor)) this.viewport.scrollTop = 0;
    }
    if (!this.anchor) {
      this.viewport.scrollTop = 0;
      this.anchor = this.captureAnchor();
    }

    this.lastW = this.viewport.clientWidth;
    this.lastH = this.viewport.clientHeight;

    this.ro = new ResizeObserver(this.handleResize);
    this.ro.observe(this.viewport);
    this.viewport.addEventListener('scroll', this.handleScroll, { passive: true });
    this.viewport.addEventListener('click', this.handleClick);
    this.viewport.addEventListener('touchstart', this.handleTouchStart, { passive: true });
    this.viewport.addEventListener('wheel', this.handleWheel, { passive: false });
    window.addEventListener('keydown', this.handleKeyDown);
    window.addEventListener('pagehide', this.handleHide);
    document.addEventListener('visibilitychange', this.handleVisibility);

    this.mounted = true;
    this.updateHud();
    this.flushAnchorNow();

    if (!this.settings.hintSeen) this.showHint();
  }

  destroy() {
    if (!this.mounted) {
      if (this.root) this.root.remove();
      return;
    }
    this.cancelAnimation();
    clearTimeout(this.idleTimer);
    clearTimeout(this.saveTimer);
    if (this.hudRaf) cancelAnimationFrame(this.hudRaf);
    this.flushProgress();
    this.mounted = false;
    if (this.ro) this.ro.disconnect();
    this.viewport.removeEventListener('scroll', this.handleScroll);
    this.viewport.removeEventListener('click', this.handleClick);
    this.viewport.removeEventListener('touchstart', this.handleTouchStart);
    this.viewport.removeEventListener('wheel', this.handleWheel);
    window.removeEventListener('keydown', this.handleKeyDown);
    window.removeEventListener('pagehide', this.handleHide);
    document.removeEventListener('visibilitychange', this.handleVisibility);
    closeSheet();
    this.root.remove();
  }

  exit() {
    this.flushProgress();
    this.onBack();
  }

  // ---------- Settings and layout ----------

  getSettings() {
    return this.settings;
  }

  applyLayout() {
    const s = this.settings;
    this.flow.dataset.font = s.font;
    this.flow.dataset.justify = String(s.justify);
    this.flow.dataset.hyphens = String(s.hyphens);
    this.flow.style.setProperty('--rd-font-size', `${s.fontSize}px`);
    this.flow.style.setProperty('--rd-line-height', String(s.lineHeight));
    this.flow.style.setProperty('--rd-measure', `${s.measure}em`);
    this.root.classList.toggle('is-clean', !s.panels);
  }

  setSettings(next) {
    this.settings = next;
    this.applyLayout();
    if (this.mounted && this.anchor) this.restoreScrollInstant(this.anchor);
    this.updateHud();
  }

  updateSettings(patch) {
    const next = this.onChangeSettings(patch);
    this.setSettings(next);
  }

  handleResize() {
    if (!this.mounted) return;
    const w = this.viewport.clientWidth;
    const h = this.viewport.clientHeight;
    if (w === this.lastW && h === this.lastH) return;
    this.lastW = w;
    this.lastH = h;
    this.cancelAnimation();
    if (this.anchor) this.restoreScrollInstant(this.anchor);
    this.updateHud();
  }

  // ---------- Position: anchor <-> scrollTop ----------

  pageState() {
    const vp = this.viewport;
    return pageInfo({
      scrollTop: vp.scrollTop,
      scrollHeight: vp.scrollHeight,
      viewportHeight: vp.clientHeight,
      overlap: this.settings.overlap,
    });
  }

  blockElementFor(anchor) {
    const block = anchor.block === 't' ? 't' : Number(anchor.block);
    const key = `${Number(anchor.chapter) || 0}:${block}`;
    return this.flow.querySelector(`[data-b="${key}"]`);
  }

  locateInBlock(blockEl, charOffset) {
    if (charOffset > 0) {
      let remain = charOffset;
      const walker = document.createTreeWalker(blockEl, NodeFilter.SHOW_TEXT);
      let node;
      while ((node = walker.nextNode())) {
        const len = node.data.length;
        if (len === 0) continue;
        if (remain <= len) {
          const range = document.createRange();
          const off = Math.min(Math.max(remain, 0), len - 1);
          range.setStart(node, off);
          range.setEnd(node, off + 1);
          const rects = range.getClientRects();
          if (rects.length) return { top: rects[0].top };
          break;
        }
        remain -= len;
      }
    }
    const rect = blockEl.getBoundingClientRect();
    return rect.height > 0 ? { top: rect.top } : null;
  }

  scrollTopForAnchor(anchor) {
    const blockEl = this.blockElementFor(anchor);
    if (!blockEl) return null;
    const vp = this.viewport;
    const pos = this.locateInBlock(blockEl, anchor.charOffset || 0);
    if (!pos) return null;
    const max = maxScroll(vp.scrollHeight, vp.clientHeight);
    return clamp(vp.scrollTop + pos.top - vp.getBoundingClientRect().top - ANCHOR_PROBE * 0, 0, max);
  }

  restoreScrollInstant(anchor) {
    const top = this.scrollTopForAnchor(anchor);
    if (top == null) return false;
    this.cancelAnimation();
    this.viewport.scrollTop = top;
    return true;
  }

  captureAnchor() {
    const vp = this.viewport;
    const blocks = this.blockEls;
    if (!blocks.length || vp.clientHeight === 0) return this.anchor;
    const vpRect = vp.getBoundingClientRect();
    const probeY = vpRect.top + ANCHOR_PROBE;

    // First block whose bottom is below the probe line.
    let lo = 0;
    let hi = blocks.length - 1;
    let idx = blocks.length - 1;
    while (lo <= hi) {
      const mid = (lo + hi) >> 1;
      const b = blocks[mid];
      const end = b.offsetTop + b.offsetHeight;
      if (end > vp.scrollTop + ANCHOR_PROBE) { idx = mid; hi = mid - 1; } else lo = mid + 1;
    }

    for (let k = idx; k < Math.min(blocks.length, idx + 4); k++) {
      const b = blocks[k];
      const br = b.getBoundingClientRect();
      if (br.height <= 0 || br.bottom <= probeY) continue;
      const y = Math.min(Math.max(br.top + 4, probeY), Math.min(br.bottom - 2, vpRect.bottom - 2));
      const range = caretRangeAt(br.left + 4, y);
      if (!range) continue;
      const startNode = range.startContainer;
      let host = startNode.nodeType === 1 ? startNode : startNode.parentElement;
      host = host && host.closest ? host.closest('[data-b]') : null;
      if (!host || !this.flow.contains(host)) continue;
      let charOffset = 0;
      try {
        const r = document.createRange();
        r.setStart(host, 0);
        r.setEnd(range.startContainer, range.startOffset);
        charOffset = r.toString().length;
      } catch { charOffset = 0; }
      return parseKey(host.dataset.b, charOffset);
    }

    const fallback = blocks[idx];
    return fallback ? parseKey(fallback.dataset.b, 0) : this.anchor;
  }

  // ---------- Scrolling and paging ----------

  cancelAnimation() {
    if (this.raf) { cancelAnimationFrame(this.raf); this.raf = 0; }
    this.anim = null;
  }

  animateTo(target, duration = TURN_MS) {
    const vp = this.viewport;
    const max = maxScroll(vp.scrollHeight, vp.clientHeight);
    const to = clamp(Math.round(target), 0, max);
    const from = vp.scrollTop;
    if (Math.abs(to - from) < 0.5) { this.cancelAnimation(); return; }
    this.cancelAnimation();
    if (prefersReducedMotion() || duration <= 0) {
      vp.scrollTop = to;
      this.flushAnchorNow();
      return;
    }
    this.anim = { from, to };
    const start = performance.now();
    const frame = (now) => {
      if (!this.anim) return;
      const t = Math.min(1, (now - start) / duration);
      vp.scrollTop = from + (to - from) * easeOutCubic(t);
      if (t < 1) {
        this.raf = requestAnimationFrame(frame);
      } else {
        this.raf = 0;
        this.anim = null;
        vp.scrollTop = to;
        this.flushAnchorNow();
      }
    };
    this.raf = requestAnimationFrame(frame);
  }

  turn(direction) {
    const state = this.pageState();
    const base = this.anim ? this.anim.to : this.viewport.scrollTop;
    const target = direction > 0 ? nextTarget(base, state.step, state.max) : prevTarget(base, state.step);
    if (Math.abs(target - base) < 0.5) {
      if (direction > 0) toast('Это конец книги');
      return;
    }
    this.animateTo(target);
  }

  next() { this.turn(1); }
  prev() { this.turn(-1); }

  jumpTo(anchor, { smooth = true } = {}) {
    const top = this.scrollTopForAnchor(anchor);
    if (top == null) {
      toast('Не удалось найти это место в книге');
      return false;
    }
    this.anchor = { chapter: Number(anchor.chapter) || 0, block: anchor.block === 't' ? 't' : Number(anchor.block) || 0, charOffset: 0 };
    if (smooth) this.animateTo(top, 280);
    else {
      this.cancelAnimation();
      this.viewport.scrollTop = top;
      this.flushAnchorNow();
    }
    return true;
  }

  scrubTo(ratio) {
    const vp = this.viewport;
    this.cancelAnimation();
    const max = maxScroll(vp.scrollHeight, vp.clientHeight);
    vp.scrollTop = Math.round(max * clamp(ratio, 0, 1));
    this.updateHud();
    return this.pageState();
  }

  finishScrub() {
    this.flushAnchorNow();
    this.saveProgressSoon(0);
  }

  // ---------- HUD and persistence ----------

  updateHud() {
    if (!this.mounted) return;
    const vp = this.viewport;
    if (vp.clientHeight === 0) return;
    const info = this.pageState();
    this.pageEl.textContent = `${info.page} / ${info.pages}`;
    this.pctEl.textContent = `${info.percent}%`;
    this.progressLine.style.setProperty('--progress', `${info.percent}%`);
    this.prevBtn.classList.toggle('is-off', info.atStart);
    this.nextBtn.classList.toggle('is-off', info.atEnd);
    this.prevBtn.setAttribute('aria-disabled', String(info.atStart));
    this.nextBtn.setAttribute('aria-disabled', String(info.atEnd));
    this.progressBtn.setAttribute('aria-label', `Страница ${info.page} из ${info.pages}, прочитано ${info.percent}%. Оглавление и переход`);
  }

  handleScroll() {
    if (this.hudRaf) return;
    this.hudRaf = requestAnimationFrame(() => {
      this.hudRaf = 0;
      this.updateHud();
    });
    clearTimeout(this.idleTimer);
    this.idleTimer = setTimeout(() => {
      this.idleTimer = 0;
      if (this.anim) return;
      this.flushAnchorNow();
    }, 140);
  }

  flushAnchorNow() {
    if (!this.mounted) return;
    const anchor = this.captureAnchor();
    if (anchor) this.anchor = anchor;
    this.updateHud();
    this.saveProgressSoon(300);
  }

  saveProgressSoon(delay = 300) {
    clearTimeout(this.saveTimer);
    this.saveTimer = setTimeout(() => {
      this.saveTimer = 0;
      this.flushProgress();
    }, delay);
  }

  flushProgress() {
    if (!this.anchor || !this.book) return;
    const info = this.pageState();
    try {
      const p = saveProgress(this.book.id, this.anchor, info.percent);
      if (p && typeof p.catch === 'function') p.catch(() => {});
    } catch { /* storage unavailable */ }
  }

  handleHide() {
    this.flushAnchorNow();
    this.flushProgress();
  }

  handleVisibility() {
    if (document.visibilityState === 'hidden') {
      this.flushAnchorNow();
      this.flushProgress();
    }
  }

  // ---------- Input ----------

  handleTouchStart() {
    if (this.anim) this.cancelAnimation();
  }

  handleWheel(e) {
    if (Math.abs(e.deltaY) < 2 && Math.abs(e.deltaX) < 2) return;
    e.preventDefault();
    const now = performance.now();
    this.cancelAnimation();
    if (now < this.wheelLockUntil) return;
    this.wheelLockUntil = now + WHEEL_LOCK_MS;
    const dir = Math.abs(e.deltaY) >= Math.abs(e.deltaX) ? e.deltaY : e.deltaX;
    if (dir > 0) this.next();
    else if (dir < 0) this.prev();
  }

  handleClick(e) {
    const link = e.target.closest ? e.target.closest('a') : null;
    if (link) {
      e.preventDefault();
      const href = link.getAttribute('href') || '';
      if (href.startsWith('#')) {
        let target = null;
        try { target = this.flow.querySelector('#' + CSS.escape(href.slice(1))); } catch { target = null; }
        if (target && target.dataset.b) this.jumpTo(parseKey(target.dataset.b, 0));
        else toast('Ссылка ведёт за пределы текста этой книги');
      }
      return;
    }
    const sel = window.getSelection && window.getSelection();
    if (sel && String(sel).trim().length > 0) return;
    const rect = this.viewport.getBoundingClientRect();
    const action = zoneAction(e.clientX - rect.left, rect.width, this.settings.zones);
    if (action === 'next') this.next();
    else if (action === 'prev') this.prev();
    else if (action === 'toggle') this.togglePanels();
  }

  handleKeyDown(e) {
    if (isSheetOpen()) return;
    const t = e.target;
    const inControl = !!(t && t.closest && t.closest('button, a, input, select, textarea, [contenteditable]'));
    switch (e.key) {
      case 'ArrowDown':
      case 'PageDown':
        e.preventDefault();
        this.next();
        break;
      case ' ':
        if (inControl) return;
        e.preventDefault();
        if (e.shiftKey) this.prev(); else this.next();
        break;
      case 'ArrowUp':
      case 'PageUp':
        e.preventDefault();
        this.prev();
        break;
      case 'ArrowRight':
        e.preventDefault();
        this.next();
        break;
      case 'ArrowLeft':
        e.preventDefault();
        this.prev();
        break;
      case 'Home':
        e.preventDefault();
        this.animateTo(0);
        break;
      case 'End':
        e.preventDefault();
        this.animateTo(maxScroll(this.viewport.scrollHeight, this.viewport.clientHeight));
        break;
      case 'Escape':
        if (!this.settings.panels) { e.preventDefault(); this.setPanels(true); }
        break;
      case '+':
      case '=':
        e.preventDefault();
        this.updateSettings({ fontSize: this.settings.fontSize + 2 });
        break;
      case '-':
      case '_':
        e.preventDefault();
        this.updateSettings({ fontSize: this.settings.fontSize - 2 });
        break;
      default:
    }
  }

  // ---------- Panels ----------

  togglePanels() {
    if (this.settings.panels) {
      this.dismissHint();
      this.updateSettings({ panels: false });
    } else {
      this.updateSettings({ panels: true });
    }
  }

  setPanels(show) {
    if (this.settings.panels === show) return;
    if (!show) this.dismissHint();
    this.updateSettings({ panels: show });
  }

  showHint() {
    if (this.hintEl) return;
    const overlapPct = Math.round(this.settings.overlap * 100);
    const stepPct = 100 - overlapPct;
    const zones = el('div', { class: 'r-zones', 'aria-hidden': 'true' },
      el('span', { class: 'z-prev' }, '← Назад'),
      el('span', { class: 'z-mid' }, 'Панели'),
      el('span', { class: 'z-next' }, 'Вперёд →'),
    );
    this.hintEl = el('div', { class: 'r-hint', role: 'note', 'aria-label': 'Подсказка по листанию' },
      el('h3', {}, 'Листается одним касанием'),
      el('p', {}, `«Вперёд» пролистывает ${stepPct}% экрана, а ${overlapPct}% прочитанного остаётся на месте — глаз держится за знакомую строку и не теряет место.`),
      this.settings.zones === 'wide' ? zones : el('p', {}, 'Листайте большими кнопками «Назад» и «Вперёд» внизу экрана.'),
      el('button', { class: 'btn btn-primary btn-lg', type: 'button', onClick: () => this.dismissHint() }, 'Понятно, читаем'),
    );
    this.root.append(this.hintEl);
  }

  dismissHint() {
    if (!this.hintEl) return;
    this.hintEl.remove();
    this.hintEl = null;
    if (!this.settings.hintSeen) this.updateSettings({ hintSeen: true });
  }

  async bookmarkHere() {
    const anchor = this.anchor || this.captureAnchor();
    if (!anchor) return;
    const info = this.describeAnchor(anchor);
    try {
      await addBookmark({ bookId: this.book.id, anchor, chapterTitle: info.chapterTitle, snippet: info.snippet });
      toast('Закладка добавлена');
    } catch {
      toast('Не удалось сохранить закладку');
    }
  }

  describeAnchor(anchor) {
    const key = `${anchor.chapter}:${anchor.block === 't' ? 't' : anchor.block}`;
    const node = this.flow.querySelector(`[data-b="${key}"]`);
    const snippet = node ? node.textContent.replace(/\s+/g, ' ').trim().slice(0, 120) : '';
    const chapter = this.book.chapters[anchor.chapter];
    return { chapterTitle: (chapter && chapter.title) || '', snippet };
  }

  currentTocOrder() {
    if (!this.anchor) return -1;
    const node = this.blockElementFor(this.anchor);
    return node ? this.blockEls.indexOf(node) : -1;
  }

  openToc() {
    openTocPanel(this);
  }

  openSettings() {
    openSettingsPanel(this);
  }

  openBookmarks() {
    openBookmarksPanel(this);
  }
}
