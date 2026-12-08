// tcl-lsp — a language server and toolchain for Tcl
// Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU Affero General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU Affero General Public License for more details.
//
// You should have received a copy of the GNU Affero General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.
//
// SPDX-License-Identifier: AGPL-3.0-or-later

'use strict';

const search = document.getElementById('index-search');
const list = document.getElementById('index-list');
const detail = document.getElementById('index-detail');
const tabs = document.getElementById('index-tabs');
const status = document.getElementById('index-status');
const palette = document.getElementById('index-palette');
const commandSearch = document.getElementById('command-search');
const commandList = document.getElementById('command-list');
const confirmDrop = document.getElementById('index-confirm');
const compiledSources = new WeakMap();
let renderedSource = '';
let catalog = [];
let routeRevision = 0;
let listRevision = 0;
let searchTimer;
let commands = [];

document.getElementById('palette-key').textContent = isMac ? '⌘ ⇧ P' : 'Ctrl ⇧ P';

function getSource() { return renderedSource; }
function setupHoverHighlighting(pane) {
  pane.addEventListener('click', event => {
    const row = event.target.closest('[data-start]');
    const source = compiledSources.get(pane);
    if (row && source) {
      const bytes = new TextEncoder().encode(source.value);
      const decoder = new TextDecoder();
      source.focus();
      source.setSelectionRange(
        decoder.decode(bytes.subarray(0, Number(row.dataset.start))).length,
        decoder.decode(bytes.subarray(0, Number(row.dataset.end))).length,
      );
    }
  });
}

function node(tag, label, css) {
  const item = document.createElement(tag);
  if (label !== undefined) item.textContent = label;
  if (css) item.className = css;
  return item;
}

function readRoute() {
  const params = new URLSearchParams(location.hash.slice(1));
  const table = ['files', 'contexts', 'artifacts'].includes(params.get('table')) ? params.get('table') : 'files';
  return { id: params.get('db'), table, key: params.get('key'), fn: params.get('fn'), property: params.get('property') };
}
function href({id, table, key, fn, property}) {
  const params = new URLSearchParams();
  if (id) params.set('db', id);
  if (table) params.set('table', table);
  if (key !== undefined && key !== null) params.set('key', key);
  if (fn) params.set('fn', fn);
  if (property) params.set('property', property);
  return '#' + params.toString();
}
function link(label, route) {
  const item = node('a', label);
  item.href = href(route);
  return item;
}

async function request(action, fields = {}) {
  const result = await fetch('/api', {
    method: 'POST',
    headers: {'Content-Type': 'application/json'},
    body: JSON.stringify({action, ...fields}),
  });
  const reply = await result.json();
  if (!result.ok) throw new Error(reply.error || 'Index request failed');
  return reply;
}

function fuzzy(label, query) {
  let index = 0;
  const text = label.toLowerCase();
  for (const char of query.toLowerCase().replace(/\s/g, '')) {
    index = text.indexOf(char, index);
    if (index < 0) return false;
    index++;
  }
  return true;
}

function databaseKind(item) {
  const source = item.producer?.source;
  if (source?.namespace === 'vm.warmup') return 'VM warmup';
  if (source?.kind === 'artifact') return 'SpecTcl';
  if (source?.kind === 'library') return 'Library';
  return source?.kind === 'workspace' ? 'Workspace' : 'Index';
}

function renderDatabaseList() {
  const query = search.value;
  const matching = catalog.filter(item => fuzzy(
    [item.label, databaseKind(item), JSON.stringify(item.producer?.source || {})].join(' '), query,
  ));
  list.replaceChildren(...matching.map(item => {
    const a = link(item.label, {id: item.id, table: item.files || !item.artifacts ? 'files' : 'artifacts'});
    a.append(node('small', item.error || databaseKind(item)));
    return a;
  }));
}

async function renderList(route, after = null) {
  if (!route.id) return renderDatabaseList();
  const revision = ++listRevision;
  if (!after) list.replaceChildren(node('p', 'Reading records…'));
  try {
    const { keys, labels, next } = await request('list', {id: route.id, table: route.table, query: search.value, after});
    if (revision !== listRevision) return;
    if (after) list.querySelector('button')?.remove();
    else list.replaceChildren();
    for (const key of keys) {
      const row = link(key.replace('\0', ' → '), {...route, key, fn: null, property: null});
      if (labels?.[key]) row.prepend(node('strong', labels[key] + ' '));
      if (key === route.key) row.setAttribute('aria-current', 'page');
      list.append(row);
    }
    if (!keys.length && !after) list.append(node('p', 'No matching records.'));
    if (next) {
      const more = node('button', 'More records');
      more.onclick = () => renderList(route, next);
      list.append(more);
    }
  } catch (error) {
    if (revision === listRevision) list.replaceChildren(node('p', error.message, 'danger'));
  }
}

const TREE_PAGE = 100;
function childPointer(parent, key) {
  return parent + '/' + String(key).replaceAll('~', '~0').replaceAll('/', '~1');
}

function relatedLink(route, related) {
  const item = link(related.label, {...related, id: related.id || route.id});
  item.addEventListener('click', event => {
    if (event.button !== 0 || event.ctrlKey || event.metaKey || event.altKey || event.shiftKey) return;
    if (related.from) history.replaceState(null, '', href({...route, property: related.from}));
  });
  return item;
}

function propertyView(route, links) {
  const byField = new Map();
  for (const related of links || []) {
    if (!byField.has(related.from)) byField.set(related.from, []);
    byField.get(related.from).push(related);
  }
  return {route, byField, focused: null};
}

function paged(parent, entries, draw, initial = 0) {
  const rows = node('div');
  parent.append(rows);
  function show(start) {
    const end = Math.min(start + TREE_PAGE, entries.length);
    rows.replaceChildren(...entries.slice(start, end).map(draw));
    if (entries.length <= TREE_PAGE) return;
    const nav = node('div', undefined, 'index-field-links');
    const previous = node('button', 'Previous');
    const next = node('button', 'Next');
    previous.disabled = start === 0;
    next.disabled = end === entries.length;
    previous.onclick = () => show(start - TREE_PAGE);
    next.onclick = () => show(start + TREE_PAGE);
    nav.append(previous, node('span', (start + 1) + '–' + end + ' of ' + entries.length), next);
    rows.append(nav);
  }
  show(Math.floor(initial / TREE_PAGE) * TREE_PAGE);
}

function annotate(field, actions, title, pointer, view) {
  if (!view) return;
  const permalink = link('#', {...view.route, property: pointer});
  permalink.className = 'index-property-link';
  permalink.setAttribute('aria-label', 'Permalink to ' + title);
  actions.append(permalink);
  const links = view.byField.get(pointer);
  if (links?.length) {
    const group = node('span', undefined, 'index-field-links');
    group.append(...links.slice(0, 3).map(related => relatedLink(view.route, related)));
    if (links.length > 3) {
      const all = node('button', 'All ' + links.length + ' links');
      all.type = 'button';
      all.onclick = event => {
        event.preventDefault();
        const panel = detail.querySelector('#related-records');
        panel.open = true;
        panel.querySelector('summary').focus();
        panel.scrollIntoView({block: 'nearest'});
      };
      group.append(all);
    }
    actions.append(group);
  }
  if (pointer === view.route.property) {
    field.classList.add('index-property-target');
    field.tabIndex = -1;
    view.focused = field;
  }
}

function tree(value, title, pointer = '', view = null) {
  if (value === null || typeof value !== 'object') {
    const leaf = node('div', undefined, 'index-atom');
    leaf.append(node('span', (title ? title + '  ' : '') + String(value)));
    annotate(leaf, leaf, title, pointer, view);
    return leaf;
  }
  const entries = Object.entries(value);
  const branch = node('details', undefined, 'index-tree');
  const summary = node('summary', title + ' (' + entries.length + ')');
  branch.append(summary);
  annotate(summary, summary, title, pointer, view);
  function expand() {
    const focus = view?.route.property;
    const target = focus?.startsWith(pointer + '/') ? focus.slice(pointer.length + 1).split('/')[0] : null;
    const index = target === null ? 0 : entries.findIndex(([key]) => childPointer('', key) === '/' + target);
    paged(branch, entries, ([key, child]) => tree(child, key, childPointer(pointer, key), view), Math.max(0, index));
  }
  if (view?.route.property?.startsWith(pointer + '/')) {
    branch.open = true;
    expand();
  } else {
    branch.addEventListener('toggle', () => {
      if (branch.open && branch.childElementCount === 1) expand();
    });
  }
  return branch;
}

function showRelated(route, links) {
  if (!links?.length) return;
  const panel = node('details', undefined, 'index-card');
  panel.id = 'related-records';
  panel.append(node('summary', 'Related items (' + links.length + ')'));
  panel.addEventListener('toggle', () => {
    if (!panel.open || panel.childElementCount > 1) return;
    paged(panel, links, related => {
      const row = node('div', undefined, 'index-related-row');
      if (related.from) row.append(link(related.from, {...route, property: related.from}), ' → ');
      row.append(relatedLink(route, related));
      return row;
    });
  });
  detail.append(panel);
}

function focusProperty(view) {
  if (!view.route.property) return;
  if (!view.focused) {
    status.textContent = 'This property is no longer present in the saved record.';
    return;
  }
  view.focused.focus({preventScroll: true});
  view.focused.scrollIntoView({block: 'center'});
}

function card(title) {
  const card = node('section', undefined, 'index-card');
  card.append(node('h3', title));
  return card;
}

function meter(label, amount, max, caption) {
  const row = node('div', undefined, 'index-meter');
  const bar = node('meter');
  bar.max = Math.max(1, max);
  bar.value = Math.max(0, amount);
  bar.setAttribute('aria-label', label);
  row.append(node('span', label), bar, node('span', caption));
  return row;
}

function evictionPanel(data) {
  const panel = card('Eviction');
  const score = data.database || data;
  if (data.policy === 'shared') panel.append(node('p', 'Shared record · protected from per-database artifact trimming', 'index-info'));
  if (data.policy === 'database') panel.append(node('p', 'Inherits retention from the database.', 'index-info'));
  if (data.policy === 'artifact') {
    panel.append(node('p', 'Oldest writes are trimmed first when the database reaches either artifact limit.', 'index-info'));
    panel.append(meter('Write order', data.writeOrder, data.latestWrite, data.writeOrder + ' / ' + data.latestWrite));
    panel.append(node('p', data.maxRecords + ' records · ' + (data.maxBytes / 1024 / 1024) + ' MiB'));
  }
  panel.append(node('strong', 'Database retention score  ' + score.score));
  const uses = score.decayedUseUnits / score.unitsPerUse;
  const cost = score.rebuildMs;
  panel.append(meter('Decayed uses', uses, 64, uses.toFixed(2)));
  panel.append(node('p', cost + ' ms rebuild ' + (score.estimated ? 'estimate' : 'measurement') + ' · ' + score.sizeKib + ' KiB · ' + (score.halfLifeSeconds / 3600) + ' h half-life'));
  panel.append(node('p', 'Last activity ' + new Date(score.lastUsedUnix * 1000).toLocaleString(), 'index-muted'));
  return panel;
}

function renderOverview() {
  detail.replaceChildren(node('h2', 'Saved indexes'));
  if (!catalog.length) {
    detail.append(node('p', 'No saved indexes. Enable persistence in your editor or run tcl index build <dirlist>.'));
    return;
  }
  const cards = node('div', undefined, 'index-cards');
  for (const item of catalog) {
    const tile = link('', {id: item.id, table: item.files || !item.artifacts ? 'files' : 'artifacts'});
    tile.className = 'index-card';
    tile.append(node('strong', item.label), node('span', item.error || (databaseKind(item) + ' · ' + item.files + ' files · ' + item.artifacts + ' artifacts')));
    if (item.eviction) tile.append(node('small', 'Retention score ' + item.eviction.score));
    cards.append(tile);
  }
  detail.append(cards);
}

function showDatabase(info, route) {
  const view = propertyView(route, info.links);
  detail.append(node('h2', info.label), node('p', info.database, 'index-muted'));
  showRelated(route, info.links);
  detail.append(evictionPanel(info.eviction));
  const provenance = card('Source and build');
  provenance.append(tree(info.producer, 'Provenance', '/producer', view));
  const storage = card('Database');
  storage.append(tree(Object.fromEntries(Object.entries(info).filter(([key]) => !['producer', 'links'].includes(key))), 'Storage metadata', '', view));
  detail.append(provenance, storage);
  focusProperty(view);
}

function showDisassembly(record, route, view) {
  const source = node('textarea');
  source.id = 'compiled-source';
  source.readOnly = true;
  source.setAttribute('aria-label', 'Cached compiler source');
  source.value = record.source;
  const sourceCard = card('Compiled source');
  annotate(source, sourceCard, 'Compiled source', '/source', view);
  sourceCard.append(source);
  const code = card('Tcl disassembly');
  const nav = node('div', undefined, 'index-actions');
  const pane = node('div');
  compiledSources.set(pane, source);
  const funcs = record.disassembly;
  // Chosen by position: the top-level script and a procedure called `::top`
  // share a name (#2417). A name in an older link still selects.
  const selected = (/^\d+$/.test(route.fn ?? '') ? funcs[Number(route.fn)] : undefined)
    || funcs.find(fn => fn.name === route.fn) || funcs[0];
  const chooser = node('select');
  chooser.setAttribute('aria-label', 'Disassembled function');
  funcs.forEach((fn, index) => {
    const option = node('option', fn.kind === 'top' ? `${fn.name} (script)` : fn.name);
    option.value = String(index);
    option.selected = fn === selected;
    chooser.append(option);
  });
  chooser.onchange = () => { location.hash = href({...route, fn: chooser.value}); };
  nav.append(chooser);
  renderedSource = record.source;
  pane.innerHTML = renderDisasmEntry(selected, 'asm');
  setupDisasmInteractions(pane, [selected], 'asm');
  code.append(nav, pane);
  const viewer = node('div', undefined, 'index-code');
  viewer.append(sourceCard, code);
  detail.append(viewer);
}

function showRecord(route, database, record) {
  const view = propertyView(route, record.links);
  detail.append(node('h2', record.kind || route.key.replace('\0', ' → ')));
  showRelated(route, record.links);
  detail.append(evictionPanel(record.eviction));
  const contents = card('Saved record');
  for (const [key, value] of Object.entries(record)) {
    if (key !== 'links' && (key !== 'source' || !record.disassembly?.length)) {
      contents.append(tree(value, key, childPointer('', key), view));
    }
  }
  const actions = node('div', undefined, 'index-actions');
  const validate = node('button', 'Validate source');
  validate.onclick = async () => {
    status.textContent = 'Validating source…';
    try {
      const result = await request('validate', route);
      const old = detail.querySelector('#validation');
      old?.remove();
      const panel = card('Validation');
      panel.id = 'validation';
      const report = tree(result, 'Source and integrity checks');
      report.open = true;
      panel.append(report);
      actions.after(panel);
      status.textContent = result.matched === true ? 'Source matches saved inputs' : result.matched === false ? 'Source differs from saved inputs' : 'Integrity check complete';
    } catch (error) { status.textContent = error.message; }
  };
  actions.append(validate);
  commands.push(['Validate source', () => validate.click()]);
  if (record.revision) {
    const drop = node('button', 'Drop record', 'danger');
    drop.onclick = () => {
      document.getElementById('drop-label').textContent = route.key.replace('\0', ' → ');
      confirmDrop.returnValue = 'cancel';
      confirmDrop.onclose = async () => {
        if (confirmDrop.returnValue !== 'drop') return;
        try {
          await request('drop', {...route, epoch: database.dropEpoch, revision: record.revision});
          location.hash = href({...route, key: null, fn: null, property: null});
        } catch (error) { status.textContent = error.message; }
      };
      confirmDrop.showModal();
    };
    actions.append(drop);
    commands.push(['Drop current record', () => drop.click()]);
  }
  detail.append(actions);
  if (record.disassembly?.length) showDisassembly(record, route, view);
  detail.append(contents);
  focusProperty(view);
}

async function renderRoute() {
  const rev = ++routeRevision;
  listRevision++;
  const route = readRoute();
  tabs.replaceChildren();
  detail.replaceChildren(node('p', 'Reading index…'));
  status.textContent = '';
  commands = [
    ['All databases', () => { location.hash = ''; }],
    ['Fuzzy search', () => search.focus()],
    ['Refresh index snapshot', () => renderRoute()],
  ];
  try {
    if (!route.id) {
      const found = await request('databases');
      if (rev !== routeRevision) return;
      catalog = found;
      renderDatabaseList();
      renderOverview();
      status.textContent = catalog.length + ' saved databases';
      return;
    }
    const info = await request('database', {id: route.id, summaryOnly: route.key !== null});
    if (rev !== routeRevision) return;
    for (const table of ['files', 'contexts', 'artifacts']) {
      const tab = link(table[0].toUpperCase() + table.slice(1), {id: route.id, table});
      if (table === route.table) tab.setAttribute('aria-current', 'page');
      tabs.append(tab);
      commands.push(['Browse ' + table, () => { location.hash = tab.hash; }]);
    }
    void renderList(route);
    detail.replaceChildren();
    if (route.key === null) showDatabase(info, route);
    else {
      const record = await request('record', route);
      if (rev === routeRevision) showRecord(route, info, record);
    }
  } catch (error) {
    if (rev === routeRevision) detail.replaceChildren(node('p', error.message, 'danger'));
  }
}

function showCommands() {
  commandSearch.value = '';
  renderCommands();
  palette.showModal();
  commandSearch.focus();
}
function renderCommands() {
  commandList.replaceChildren(...commands.filter(([label]) => fuzzy(label, commandSearch.value)).map(([label, run]) => {
    const button = node('button', label);
    button.onclick = () => { palette.close(); run(); };
    return button;
  }));
}
function moveFocus(event, container) {
  if (!['ArrowDown', 'ArrowUp'].includes(event.key)) return;
  const items = [...container.querySelectorAll('a,button')];
  if (!items.length) return;
  event.preventDefault();
  const current = items.indexOf(document.activeElement);
  const step = event.key === 'ArrowDown' ? 1 : -1;
  items[Math.max(0, Math.min(items.length - 1, current + step))].focus();
}
search.addEventListener('input', () => {
  clearTimeout(searchTimer);
  searchTimer = setTimeout(() => renderList(readRoute()), 135);
});
search.addEventListener('keydown', event => moveFocus(event, list));
list.addEventListener('keydown', event => moveFocus(event, list));
palette.addEventListener('keydown', event => moveFocus(event, commandList));
commandSearch.addEventListener('input', renderCommands);
document.getElementById('commands').onclick = showCommands;
document.addEventListener('keydown', event => {
  if ((event.metaKey || event.ctrlKey) && event.shiftKey && event.key.toLowerCase() === 'p') {
    event.preventDefault();
    if (palette.open) palette.close(); else if (!confirmDrop.open) showCommands();
  } else if (event.key === '/' && !event.target.matches('input,textarea,select') && !palette.open && !confirmDrop.open) {
    event.preventDefault();
    search.focus();
  }
});
window.addEventListener('hashchange', renderRoute);
void renderRoute();
