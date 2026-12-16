import { el, clear, icon, toast } from './dom.js';
import { listBooks, importBook, deleteBook, seedIfNeeded } from '../store/library.js';
import { THEMES } from '../store/settings.js';

const ACCEPT = '.fb2,.epub,.txt,application/epub+zip,text/plain';
const SUPPORTED = /\.(fb2|epub|txt)$/i;

const RU_PLURAL = new Intl.PluralRules('ru');
const RU_FORMS = { one: 0, few: 1, many: 2, other: 2 };

function plural(n, forms) {
  return forms[RU_FORMS[RU_PLURAL.select(Math.abs(n))]];
}

function initials(title) {
  const words = String(title || '').replace(/[«»"'()]/g, '').split(/\s+/).filter((w) => w.length > 1);
  if (!words.length) return 'MR';
  return words.slice(0, 2).map((w) => w[0].toUpperCase()).join('');
}

export async function renderLibrary(host, { settings, onOpen }) {
  document.body.dataset.screen = 'library';
  document.title = 'MiniReader — библиотека';

  const overlapPct = Math.round(settings.overlap * 100);
  const stepPct = 100 - overlapPct;
  const themeLabel = (THEMES.find((t) => t.id === settings.theme) || {}).label || 'Бумага';

  const screen = el('main', { class: 'library', 'aria-label': 'Библиотека книг' });
  const wrap = el('div', { class: 'lib-wrap' });
  const listRegion = el('section', { 'aria-label': 'Книги на полке' });

  const fileInput = el('input', { type: 'file', accept: ACCEPT, multiple: true, hidden: true, tabindex: '-1', 'aria-hidden': 'true' });
  const addLabel = el('span', {}, 'Добавить книгу');
  const addBtn = el('button', { class: 'btn btn-primary btn-lg', type: 'button', onClick: () => fileInput.click() }, icon('upload', 24), addLabel);

  const header = el('header', { class: 'lib-head' },
    el('div', { class: 'lib-intro' },
      el('p', { class: 'lib-eyebrow' }, icon('bookOpen', 18), 'MiniReader'),
      el('h1', { class: 'lib-title' }, 'Читалка, рассчитанная на палец, а не на мышку'),
      el('p', { class: 'lib-lead' },
        `Одно касание «Вперёд» пролистывает ${stepPct}% экрана: ${overlapPct}% прочитанного остаётся на месте, поэтому глаз держится за знакомую строку. Крупные кнопки, пересчёт страниц при повороте и масштабе 175–200%.`),
      el('div', { class: 'lib-mode' },
        el('span', { class: 'chip' }, 'Листание: ', el('strong', {}, `${stepPct}% экрана`)),
        el('span', { class: 'chip' }, 'Видно с прошлой страницы: ', el('strong', {}, `${overlapPct}%`)),
        el('span', { class: 'chip' }, 'Тема: ', el('strong', {}, themeLabel)),
        el('span', { class: 'chip' }, 'Шрифт: ', el('strong', {}, `${settings.fontSize} px`)),
      ),
    ),
    el('div', { class: 'lib-actions' }, addBtn, fileInput),
  );

  const foot = el('p', { class: 'lib-foot' },
    'Поддерживаются FB2, EPUB и TXT (включая кодировку Windows-1251). Книги и прогресс хранятся только на этом устройстве, в памяти браузера.');

  wrap.append(header, listRegion, foot);
  screen.append(wrap);
  clear(host);
  host.append(screen);

  let books = [];

  function setBusy(busy, text) {
    addBtn.disabled = busy;
    addLabel.textContent = busy ? text : 'Добавить книгу';
  }

  function showSkeleton() {
    listRegion.replaceChildren(el('div', { class: 'shelf shelf-skeleton', 'aria-busy': 'true', 'aria-label': 'Загружаем полку' },
      [0, 1, 2].map(() => el('div', { class: 'book-card' },
        el('div', { class: 'sk sk-cover' }),
        el('div', {}, el('div', { class: 'sk sk-line w-70' }), el('div', { class: 'sk sk-line w-45' }), el('div', { class: 'sk sk-line w-90' })),
      )),
    ));
  }

  function renderError(err) {
    listRegion.replaceChildren(el('div', { class: 'state-card is-error', role: 'alert' },
      icon('alert', 28),
      el('h2', {}, 'Не удалось открыть полку'),
      el('p', {}, `Хранилище браузера недоступно: ${err && err.message ? err.message : 'неизвестная ошибка'}. Проверьте, что не включён приватный режим, и попробуйте ещё раз.`),
      el('button', { class: 'btn btn-secondary btn-lg', type: 'button', onClick: () => load() }, icon('refresh', 22), 'Повторить'),
    ));
  }

  function renderEmpty() {
    listRegion.replaceChildren(el('div', { class: 'state-card' },
      icon('bookOpen', 28),
      el('h2', {}, 'Полка пока пуста'),
      el('p', {}, 'Добавьте книгу в формате FB2, EPUB или TXT — она останется в памяти браузера и откроется с того места, где вы остановились.'),
      el('button', { class: 'btn btn-primary btn-lg', type: 'button', onClick: () => fileInput.click() }, icon('upload', 24), 'Добавить книгу'),
    ));
  }

  function bookCard(book) {
    const pct = Math.max(0, Math.min(100, Math.round(book.percent || 0)));
    const cover = book.cover
      ? el('div', { class: 'book-cover has-image' }, el('img', { src: book.cover, alt: '', loading: 'lazy' }))
      : el('div', { class: 'book-cover', 'aria-hidden': 'true' },
        el('span', { class: 'book-cover-initials' }, initials(book.title)),
        el('span', { class: 'book-cover-format' }, book.format),
      );

    const openBtn = el('button', {
      class: 'book-open', type: 'button',
      'aria-label': `Открыть книгу «${book.title}»${book.started ? `, прочитано ${pct}%` : ''}`,
      onClick: () => onOpen(book.id),
    },
      cover,
      el('div', { class: 'book-body' },
        el('h3', { class: 'book-title' }, book.title),
        el('p', { class: 'book-author' }, book.author || 'Автор не указан'),
        el('div', { class: 'book-progress' },
          el('div', { class: 'progress-track', role: 'progressbar', 'aria-valuemin': '0', 'aria-valuemax': '100', 'aria-valuenow': String(pct), 'aria-label': 'Прочитано' },
            el('div', { class: 'progress-fill', style: { width: `${pct}%` } })),
          el('div', { class: 'book-meta' },
            el('span', {}, book.started ? el('strong', {}, `Продолжить · ${pct}%`) : 'Не начата'),
            el('span', {}, `${String(book.format).toUpperCase()} · ${book.chapters} ${plural(book.chapters, ['глава', 'главы', 'глав'])}`),
          ),
        ),
      ),
    );

    const delBtn = el('button', {
      class: 'icon-btn book-delete', type: 'button',
      'aria-label': `Удалить книгу «${book.title}»`, title: 'Удалить книгу',
    }, icon('trash', 22));
    let confirmTimer = 0;
    const resetDelete = () => {
      clearTimeout(confirmTimer);
      delBtn.classList.remove('is-confirm');
      delBtn.replaceChildren(icon('trash', 22));
      delBtn.setAttribute('aria-label', `Удалить книгу «${book.title}»`);
    };
    delBtn.addEventListener('click', async () => {
      if (!delBtn.classList.contains('is-confirm')) {
        delBtn.classList.add('is-confirm');
        delBtn.replaceChildren(icon('trash', 18), el('span', {}, 'Точно?'));
        delBtn.setAttribute('aria-label', `Подтвердите удаление книги «${book.title}»`);
        confirmTimer = setTimeout(resetDelete, 3200);
        return;
      }
      clearTimeout(confirmTimer);
      delBtn.disabled = true;
      try {
        await deleteBook(book.id);
        toast(`«${book.title}» удалена с полки`);
        await load();
      } catch {
        toast('Не удалось удалить книгу');
        delBtn.disabled = false;
        resetDelete();
      }
    });

    return el('li', {}, el('article', { class: 'book-card' }, openBtn, delBtn));
  }

  function renderShelf() {
    if (!books.length) { renderEmpty(); return; }
    const readCount = books.filter((b) => b.started).length;
    const title = el('div', { class: 'lib-section-title' },
      el('span', {}, 'На полке'),
      el('span', { class: 'lib-count' }, `${books.length} ${plural(books.length, ['книга', 'книги', 'книг'])} · ${readCount ? `читаете ${readCount}` : 'ещё ничего не начато'}`),
    );
    listRegion.replaceChildren(title, el('ul', { class: 'shelf' }, books.map(bookCard)));
  }

  async function load() {
    showSkeleton();
    try {
      await seedIfNeeded();
      books = await listBooks();
      renderShelf();
    } catch (err) {
      console.error('MiniReader library:', err);
      renderError(err);
    }
  }

  async function handleFiles(fileList) {
    const files = Array.from(fileList || []);
    if (!files.length || addBtn.disabled) return;
    const failed = [];
    let done = 0;
    setBusy(true, `Импорт 0 из ${files.length}…`);
    for (const file of files) {
      try {
        if (!SUPPORTED.test(file.name)) throw new Error('поддерживаются только FB2, EPUB и TXT');
        const bytes = new Uint8Array(await file.arrayBuffer());
        await importBook({ name: file.name, bytes });
        done++;
      } catch (err) {
        failed.push(`«${file.name}»: ${err && err.message ? err.message : 'не удалось открыть'}`);
      }
      setBusy(true, `Импорт ${done + failed.length} из ${files.length}…`);
    }
    setBusy(false, '');
    if (failed.length) {
      toast(`Добавлено: ${done}. Не удалось — ${failed.join('; ')}`, 6500);
    } else {
      toast(`Добавлено ${done} ${plural(done, ['книга', 'книги', 'книг'])}`);
    }
    await load();
  }

  fileInput.addEventListener('change', async () => {
    const files = Array.from(fileInput.files || []);
    fileInput.value = '';
    await handleFiles(files);
  });

  // Drag & drop (desktop / tablet with mouse or touch drag from Explorer)
  let dragDepth = 0;
  let veil = null;
  const hasFiles = (e) => e.dataTransfer && Array.from(e.dataTransfer.types || []).includes('Files');
  const onDragEnter = (e) => {
    if (!hasFiles(e)) return;
    e.preventDefault();
    dragDepth++;
    if (!veil) {
      veil = el('div', { class: 'drop-veil' }, 'Отпустите, чтобы положить книгу на полку');
      document.body.append(veil);
    }
  };
  const onDragOver = (e) => { if (hasFiles(e)) e.preventDefault(); };
  const onDragLeave = () => {
    dragDepth = Math.max(0, dragDepth - 1);
    if (!dragDepth && veil) { veil.remove(); veil = null; }
  };
  const onDrop = (e) => {
    if (!hasFiles(e)) return;
    e.preventDefault();
    dragDepth = 0;
    if (veil) { veil.remove(); veil = null; }
    handleFiles(e.dataTransfer.files);
  };
  screen.addEventListener('dragenter', onDragEnter);
  screen.addEventListener('dragover', onDragOver);
  screen.addEventListener('dragleave', onDragLeave);
  screen.addEventListener('drop', onDrop);

  await load();

  return () => {
    if (veil) { veil.remove(); veil = null; }
  };
}
