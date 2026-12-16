import { el, icon, toast } from './dom.js';
import { openSheet, closeSheet } from './sheets.js';
import { THEMES, FONTS, OVERLAPS, ZONE_PRESETS, LIMITS, DEFAULT_SETTINGS } from '../store/settings.js';
import { listBookmarks, deleteBookmark } from '../store/library.js';

function stepperRow({ label, hint, minusLabel, plusLabel, onStep, getText, getDisabled }) {
  const value = el('span', { class: 'field-value', 'aria-live': 'polite' }, '');
  const minus = el('button', { type: 'button', 'aria-label': minusLabel, title: minusLabel, onClick: () => onStep(-1) }, icon('minus', 24));
  const plus = el('button', { type: 'button', 'aria-label': plusLabel, title: plusLabel, onClick: () => onStep(1) }, icon('plus', 24));
  const node = el('div', { class: 'field' },
    el('div', { class: 'field-row' },
      el('div', { class: 'field-text' },
        el('div', { class: 'field-label' }, label),
        hint ? el('p', { class: 'field-hint' }, hint) : null,
      ),
      el('div', { class: 'stepper', role: 'group', 'aria-label': label }, minus, value, plus),
    ),
  );
  const sync = (s) => {
    value.textContent = getText(s);
    const d = getDisabled(s);
    minus.disabled = d.minus;
    plus.disabled = d.plus;
  };
  return { node, sync };
}

function segRow({ label, hint, options, get, onPick, setHint }) {
  const buttons = new Map();
  const seg = el('div', { class: 'seg', role: 'group', 'aria-label': label });
  for (const opt of options) {
    const btn = el('button', { type: 'button', 'aria-pressed': 'false', onClick: () => onPick(opt.id) },
      opt.swatch ? el('span', { class: 'swatch', style: { background: opt.swatch }, 'aria-hidden': 'true' }) : null,
      opt.label,
      opt.tag ? el('span', { class: 'tag' }, opt.tag) : null,
    );
    buttons.set(opt.id, btn);
    seg.append(btn);
  }
  const hintEl = el('p', { class: 'field-hint' }, hint || '');
  const node = el('div', { class: 'field' },
    el('div', { class: 'field-label' }, label),
    seg,
    hintEl,
  );
  const sync = (s) => {
    for (const [id, btn] of buttons) btn.setAttribute('aria-pressed', String(get(s) === id));
    if (setHint) hintEl.textContent = setHint(s);
    else if (hint) hintEl.textContent = hint;
  };
  return { node, sync };
}

function switchRow({ label, hint, get, onToggle }) {
  let current = false;
  const sw = el('button', {
    class: 'switch', type: 'button', role: 'switch', 'aria-checked': 'false', 'aria-label': label,
    onClick: () => onToggle(!current),
  });
  const node = el('div', { class: 'field' },
    el('div', { class: 'field-row' },
      el('div', { class: 'field-text' },
        el('div', { class: 'field-label' }, label),
        hint ? el('p', { class: 'field-hint' }, hint) : null,
      ),
      sw,
    ),
  );
  const sync = (s) => {
    current = !!get(s);
    sw.setAttribute('aria-checked', String(current));
  };
  return { node, sync };
}

function overlapHint(overlap) {
  const o = Math.round(overlap * 100);
  const step = 100 - o;
  if (!o) return 'Одно нажатие «Вперёд» пролистывает 100% экрана, перекрытия нет — страницы сменяются встык.';
  return `Одно нажатие «Вперёд» пролистывает ${step}% экрана. ${o}% прочитанного остаётся видно — глаз держится за знакомую строку и не теряет место.`;
}

export function openSettingsPanel(reader) {
  const syncers = [];
  let sync = () => {};
  const apply = (patch) => {
    reader.updateSettings(patch);
    sync();
  };
  const bump = (key, delta, [min, max], round) => {
    const s = reader.getSettings();
    const next = Math.min(max, Math.max(min, round(s[key] + delta)));
    apply({ [key]: next });
  };

  const font = segRow({
    label: 'Шрифт',
    options: FONTS,
    get: (s) => s.font,
    onPick: (id) => apply({ font: id }),
  });

  const size = stepperRow({
    label: 'Размер шрифта',
    hint: `от ${LIMITS.fontSize[0]} до ${LIMITS.fontSize[1]} px`,
    minusLabel: 'Уменьшить шрифт',
    plusLabel: 'Увеличить шрифт',
    onStep: (d) => bump('fontSize', d * 2, LIMITS.fontSize, Math.round),
    getText: (s) => `${s.fontSize} px`,
    getDisabled: (s) => ({ minus: s.fontSize <= LIMITS.fontSize[0], plus: s.fontSize >= LIMITS.fontSize[1] }),
  });

  const lineHeight = stepperRow({
    label: 'Межстрочный интервал',
    minusLabel: 'Уменьшить интервал',
    plusLabel: 'Увеличить интервал',
    onStep: (d) => bump('lineHeight', d * 0.05, LIMITS.lineHeight, (v) => Math.round(v * 100) / 100),
    getText: (s) => s.lineHeight.toFixed(2).replace('.', ','),
    getDisabled: (s) => ({ minus: s.lineHeight <= LIMITS.lineHeight[0], plus: s.lineHeight >= LIMITS.lineHeight[1] }),
  });

  const measure = stepperRow({
    label: 'Ширина колонки',
    hint: `от ${LIMITS.measure[0]} до ${LIMITS.measure[1]} знаков.em`,
    minusLabel: 'Уже колонка',
    plusLabel: 'Шире колонка',
    onStep: (d) => bump('measure', d * 2, LIMITS.measure, Math.round),
    getText: (s) => `${s.measure}`,
    getDisabled: (s) => ({ minus: s.measure <= LIMITS.measure[0], plus: s.measure >= LIMITS.measure[1] }),
  });

  const theme = segRow({
    label: 'Тема',
    options: THEMES,
    get: (s) => s.theme,
    onPick: (id) => apply({ theme: id }),
  });

  const overlap = segRow({
    label: 'Перекрытие страниц',
    options: OVERLAPS.map((o) => ({ id: o, label: `${Math.round(o * 100)}%`, tag: o === DEFAULT_SETTINGS.overlap ? 'рекомендуется' : null })),
    get: (s) => s.overlap,
    onPick: (o) => apply({ overlap: o }),
    setHint: (s) => overlapHint(s.overlap),
  });

  const justify = switchRow({
    label: 'Выравнивание по ширине',
    hint: 'Ровный правый край полосы, как в бумажной книге.',
    get: (s) => s.justify,
    onToggle: (v) => apply({ justify: v }),
  });

  const hyphens = switchRow({
    label: 'Переносы слов',
    hint: 'Переносит длинные слова по слогам — меньше пустых промежутков в строке.',
    get: (s) => s.hyphens,
    onToggle: (v) => apply({ hyphens: v }),
  });

  const zones = segRow({
    label: 'Зоны касания',
    options: ZONE_PRESETS.map((z) => ({ id: z.id, label: z.label })),
    get: (s) => s.zones,
    onPick: (id) => apply({ zones: id }),
    setHint: (s) => (ZONE_PRESETS.find((z) => z.id === s.zones) || {}).hint || '',
  });

  syncers.push(font.sync, size.sync, lineHeight.sync, measure.sync, theme.sync, overlap.sync, justify.sync, hyphens.sync, zones.sync);
  sync = () => syncers.forEach((fn) => fn(reader.getSettings()));
  sync();

  const content = el('div', {},
    el('p', { class: 'sheet-note' }, 'Изменения применяются сразу. Строка, которую вы читали, остаётся на том же месте экрана — даже после смены шрифта или поворота планшета.'),
    font.node, size.node, lineHeight.node, measure.node, theme.node, overlap.node, justify.node, hyphens.node, zones.node,
  );
  return openSheet({ title: 'Настройки чтения', content });
}

export function openTocPanel(reader) {
  const content = el('div');
  const info = reader.pageState();

  const caption = el('p', { class: 'sheet-note', 'aria-live': 'polite' }, `Страница ${info.page} из ${info.pages} · прочитано ${info.percent}%`);
  const ratio = info.max > 0 ? Math.min(1, reader.viewport.scrollTop / info.max) : 0;
  const range = el('input', {
    class: 'slider', type: 'range', min: '0', max: '1000', step: '1', value: String(Math.round(ratio * 1000)),
    'aria-label': 'Переход к позиции в книге',
  });
  const setFill = (pct) => range.style.setProperty('--fill', `${pct}%`);
  setFill(Math.round(ratio * 100));
  range.addEventListener('input', () => {
    const r = Number(range.value) / 1000;
    const st = reader.scrubTo(r);
    caption.textContent = `Страница ${st.page} из ${st.pages} · прочитано ${st.percent}%`;
    setFill(Math.round(r * 100));
  });
  range.addEventListener('change', () => { reader.finishScrub(); closeSheet(); });

  content.append(
    el('div', { class: 'field' }, caption, range),
    el('div', { class: 'sheet-actions' },
      el('button', { class: 'btn btn-secondary', type: 'button', onClick: () => { closeSheet(); reader.openBookmarks(); } }, icon('bookmark', 22), 'Закладки'),
      el('button', { class: 'btn btn-secondary', type: 'button', onClick: async () => { closeSheet(); await reader.bookmarkHere(); } }, icon('plus', 22), 'Закладка здесь'),
    ),
  );

  const toc = reader.getToc();
  if (!toc.length) {
    content.append(el('p', { class: 'sheet-empty' }, 'В этой книге нет заголовков — ориентируйтесь по полосе прогресса выше.'));
  } else {
    const currentOrder = reader.currentTocOrder();
    let current = null;
    for (const item of toc) if (item.order <= currentOrder) current = item;
    const list = el('ul', { class: 'jump-list' });
    for (const item of toc) {
      list.append(el('li', { class: 'jump-item' },
        el('button', {
          class: `jump-btn${current && current.id === item.id ? ' is-current' : ''}`,
          type: 'button',
          onClick: () => {
            closeSheet();
            reader.jumpTo({ chapter: item.chapter, block: item.block, charOffset: 0 }, { smooth: true });
          },
        }, el('span', { class: 'jump-title' }, item.title)),
      ));
    }
    content.append(el('p', { class: 'sheet-note' }, `Пунктов оглавления: ${toc.length} — по заголовкам книги.`), list);
    const sheet = openSheet({ title: 'Оглавление', content, wide: true });
    requestAnimationFrame(() => {
      const cur = sheet.sheet.querySelector('.is-current');
      if (cur) cur.scrollIntoView({ block: 'center' });
    });
    return sheet;
  }
  return openSheet({ title: 'Оглавление', content, wide: true });
}

export async function openBookmarksPanel(reader) {
  let marks = [];
  const reload = async () => {
    try { marks = await listBookmarks(reader.book.id); } catch { marks = []; }
  };
  await reload();

  const listWrap = el('div');
  const addBtn = el('button', {
    class: 'btn btn-primary', type: 'button',
    onClick: async () => { await reader.bookmarkHere(); await reload(); refresh(); },
  }, icon('plus', 22), 'Закладка в текущем месте');

  function refresh() {
    listWrap.replaceChildren();
    if (!marks.length) {
      listWrap.append(el('p', { class: 'sheet-empty' }, 'Закладок пока нет. Нажмите «Закладка в текущем месте» — она появится здесь.'));
      return;
    }
    const list = el('ul', { class: 'jump-list' });
    for (const m of marks) {
      const when = new Date(m.createdAt).toLocaleDateString('ru-RU', { day: 'numeric', month: 'long' });
      list.append(el('li', { class: 'jump-item' },
        el('button', {
          class: 'jump-btn', type: 'button',
          onClick: () => { closeSheet(); reader.jumpTo(m.anchor, { smooth: true }); },
        },
          el('span', { class: 'jump-title' }, m.chapterTitle || 'Закладка'),
          el('span', { class: 'jump-sub' }, m.snippet || 'Без текста'),
          el('span', { class: 'jump-sub' }, `Добавлена ${when}`),
        ),
        el('button', {
          class: 'icon-btn jump-del', type: 'button', 'aria-label': 'Удалить закладку', title: 'Удалить',
          onClick: async () => {
            try { await deleteBookmark(m.id); } catch { toast('Не удалось удалить закладку'); return; }
            marks = marks.filter((x) => x.id !== m.id);
            refresh();
          },
        }, icon('trash', 22)),
      ));
    }
    listWrap.append(list);
  }

  refresh();
  const content = el('div', {}, el('div', { class: 'sheet-actions' }, addBtn), listWrap);
  return openSheet({ title: 'Закладки', content });
}
