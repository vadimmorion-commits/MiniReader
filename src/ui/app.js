import { loadSettings, saveSettings } from '../store/settings.js';
import { getBook } from '../store/library.js';
import { renderLibrary } from './library.js';
import { Reader } from './reader.js';
import { el, icon, clear } from './dom.js';
import { closeSheet } from './sheets.js';

const root = document.getElementById('app');
const state = { settings: loadSettings(), reader: null, cleanupLibrary: null };

const THEME_COLORS = { paper: '#f8f1e3', sepia: '#f3e6c8', day: '#fdfdfb', night: '#15171b' };

function applyTheme(theme) {
  document.documentElement.dataset.theme = theme;
  const meta = document.querySelector('meta[name="theme-color"]');
  if (meta) meta.setAttribute('content', THEME_COLORS[theme] || THEME_COLORS.paper);
}

function persistSettings(patch) {
  state.settings = saveSettings({ ...state.settings, ...patch });
  applyTheme(state.settings.theme);
  return state.settings;
}

function teardown() {
  closeSheet();
  if (state.reader) {
    state.reader.destroy();
    state.reader = null;
  }
  if (state.cleanupLibrary) {
    state.cleanupLibrary();
    state.cleanupLibrary = null;
  }
}

function renderReaderLoading() {
  document.body.dataset.screen = 'reader';
  document.title = 'MiniReader — открываем книгу';
  const lines = el('div', { class: 'reader-loading-lines', 'aria-hidden': 'true' },
    [92, 100, 84, 96, 70, 100, 88, 60].map((w) => el('div', { class: 'sk sk-line', style: { width: `${w}%`, height: '18px' } })));
  root.replaceChildren(el('div', { class: 'reader', role: 'status', 'aria-label': 'Открываем книгу' },
    el('div', { class: 'reader-state' }, lines)));
}

function renderReaderError(message, retry) {
  const back = el('button', { class: 'btn btn-primary btn-lg', type: 'button', onClick: () => { location.hash = '#/'; } }, icon('chevronLeft', 22), 'К библиотеке');
  root.replaceChildren(el('div', { class: 'reader' },
    el('div', { class: 'reader-state', role: 'alert' },
      icon('alert', 32),
      el('h2', {}, 'Книга не открылась'),
      el('p', {}, message),
      el('div', { class: 'sheet-actions' },
        retry ? el('button', { class: 'btn btn-secondary btn-lg', type: 'button', onClick: retry }, icon('refresh', 22), 'Повторить') : null,
        back,
      ),
    )));
}

async function openReader(id) {
  renderReaderLoading();
  let book;
  try {
    book = await getBook(id);
  } catch (err) {
    renderReaderError(`Хранилище браузера недоступно: ${err && err.message ? err.message : 'ошибка чтения'}.`, () => openReader(id));
    return;
  }
  if (!book) {
    renderReaderError('Этой книги нет в библиотеке на устройстве. Возможно, она была удалена или хранилище браузера очищено.', null);
    return;
  }
  document.title = `${book.title} — MiniReader`;
  const reader = new Reader({
    host: root,
    book,
    settings: state.settings,
    onChangeSettings: persistSettings,
    onBack: () => { location.hash = '#/'; },
  });
  state.reader = reader;
  try {
    await reader.mount();
  } catch (err) {
    console.error('MiniReader reader:', err);
    reader.destroy();
    state.reader = null;
    renderReaderError(`Не удалось показать текст книги: ${err && err.message ? err.message : 'неизвестная ошибка'}.`, () => openReader(id));
  }
}

async function route() {
  teardown();
  const match = /^#\/read\/(.+)$/.exec(location.hash || '');
  if (match) {
    let id = match[1];
    try { id = decodeURIComponent(id); } catch { /* keep raw */ }
    await openReader(id);
    return;
  }
  clear(root);
  try {
    state.cleanupLibrary = await renderLibrary(root, { settings: state.settings, onOpen: (id) => { location.hash = `#/read/${encodeURIComponent(id)}`; } });
  } catch (err) {
    console.error('MiniReader app:', err);
  }
}

applyTheme(state.settings.theme);
window.addEventListener('hashchange', () => { route(); });
route();

if ('serviceWorker' in navigator && /^https?:$/.test(location.protocol)) {
  window.addEventListener('load', () => {
    navigator.serviceWorker.register('sw.js').catch(() => { /* offline cache is optional */ });
  });
}
