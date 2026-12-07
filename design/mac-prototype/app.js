// 사카두 맥 화면 시안: 상태, 그리기, 입력.
// A안(Finder 뼈대)과 B안(사카두 고유)이 같은 상태와 같은 부품을 쓰고, 창 뼈대와 몇 가지 모양만 다르다.
'use strict';

const $ = (s, el = document) => el.querySelector(s);
const $$ = (s, el = document) => [...el.querySelectorAll(s)];
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]);
const SPL = TOKENS.space.find((s) => s.name === 'SP_L').v;

// ── 형식 ───────────────────────────────────────────────
const NOW = new Date();
const ymd = (d) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
const TODAY = ymd(NOW);
const YESTERDAY = ymd(new Date(NOW.getTime() - 86400000));

function fmtSize(n) {
  if (!n || n.type === 'folder' || n.type === 'drive' || n.type === 'nas' || n.size == null) return '';
  return fmtBytes(n.size);
}
function fmtBytes(b) {
  if (b < 1000) return `${b} B`;
  const u = ['KB', 'MB', 'GB', 'TB'];
  let v = b / 1000, i = 0;
  while (v >= 1000 && i < u.length - 1) { v /= 1000; i++; }
  return `${v < 10 ? v.toFixed(1).replace(/\.0$/, '') : Math.round(v)} ${u[i]}`;
}
function fmtDate(d) {
  if (!d) return '';
  if (d === TODAY) return '오늘';
  if (d === YESTERDAY) return '어제';
  const [y, m, day] = d.split('-').map(Number);
  return y === NOW.getFullYear() ? `${m}월 ${day}일` : `${y}. ${m}. ${day}.`;
}

// ── 초성과 검색어 ──────────────────────────────────────
const CHO = 'ㄱㄲㄴㄷㄸㄹㅁㅂㅃㅅㅆㅇㅈㅉㅊㅋㅌㅍㅎ';
function chosung(s) {
  let o = '';
  for (const ch of s) {
    const c = ch.charCodeAt(0) - 0xac00;
    o += c >= 0 && c < 11172 ? CHO[Math.floor(c / 588)] : ch;
  }
  return o;
}
const isCho = (t) => /^[ㄱ-ㅎ]+$/.test(t);
function termAt(hay, t) {
  return isCho(t) ? chosung(hay).indexOf(t) : hay.toLowerCase().indexOf(t.toLowerCase());
}
function parseQuery(q) {
  q = (q || '').trim();
  if (!q) return null;
  const pathMode = q.endsWith('/') && q.length > 1;
  if (pathMode) q = q.slice(0, -1);
  const groups = q.split('|').map((g) => g.trim().split(/\s+/).filter(Boolean)).filter((g) => g.length);
  return groups.length ? { groups, pathMode } : null;
}
function matchGroup(pq, n) {
  const hay = pq.pathMode ? n.path : n.name;
  return pq.groups.find((g) => g.every((t) => termAt(hay, t) >= 0));
}
function hl(name, pq) {
  if (!pq || pq.pathMode) return esc(name);
  const g = pq.groups.find((gr) => gr.every((t) => termAt(name, t) >= 0));
  if (!g) return esc(name);
  const mark = new Array(name.length).fill(false);
  for (const t of g) {
    const i = termAt(name, t);
    for (let k = i; k < i + t.length && k < name.length; k++) mark[k] = true;
  }
  let out = '', on = false;
  for (let k = 0; k < name.length; k++) {
    if (mark[k] && !on) { out += '<mark>'; on = true; }
    if (!mark[k] && on) { out += '</mark>'; on = false; }
    out += esc(name[k]);
  }
  return out + (on ? '</mark>' : '');
}

// ── 상태 ───────────────────────────────────────────────
let tabSeq = 0;
function mkTab(path, view = 'list', extra = {}) {
  return { id: 't' + ++tabSeq, path, view, iconSize: 80, hist: [], fwd: [], sel: [], anchor: null, filter: '', start: !path, sort: { key: 'name', asc: true }, ...extra };
}
const WS_COLORS = ['#2F6FEB', '#1E9E5A', '#D9731A', '#D6457C', '#0F9AA8'];
const ACCENTS = { blue: null, green: '#1E9E5A', orange: '#D9731A', pink: '#D6457C', teal: '#0F9AA8' };

const S = {
  dir: localStorage.getItem('sk.dir') || 'a',
  tabStyle: localStorage.getItem('sk.tabs') ?? (localStorage.getItem('sk.dir') ? '' : 'folder'), // 빈 값 = 방향 기본값, 처음 열면 정한 조합
  viewAt: localStorage.getItem('sk.viewat') ?? (localStorage.getItem('sk.dir') ? '' : 'pop'),
  theme: localStorage.getItem('sk.theme') || (matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light'),
  themeMode: 'system',
  wsi: 0,
  ws: [
    {
      name: '제주살이 정리', color: WS_COLORS[0], glyph: 'photo', layout: '2h', active: 0,
      panes: [
        { tabs: [mkTab('~/사진/제주살이', 'icon'), mkTab('~/다운로드')], cur: 0 },
        { tabs: [mkTab('~/업무/2026 4분기'), mkTab('~/문서')], cur: 0 },
      ],
      pinned: ['~/사진/제주살이', '~/문서/맛집 메모.md', '~/문서/숙소 안내.pdf'],
    },
    {
      name: '업무', color: WS_COLORS[1], glyph: 'briefcase', layout: '3', active: 0,
      panes: [
        { tabs: [mkTab('~/업무/2026 4분기')], cur: 0 },
        { tabs: [mkTab('~/문서/계약서'), mkTab('~/문서/회의록')], cur: 0 },
        { tabs: [mkTab('~/다운로드', 'compact')], cur: 0 },
      ],
      pinned: ['~/업무/2026 4분기', '~/문서/계약서', '~/문서/회의록'],
    },
    {
      name: '사카두 개발', color: WS_COLORS[2], glyph: 'code', layout: '1', active: 0,
      panes: [{ tabs: [mkTab('~/프로젝트/sakadu'), mkTab('~/프로젝트/sakadu/docs')], cur: 0 }],
      pinned: ['~/프로젝트/sakadu', '~/프로젝트/sakadu/src', '~/프로젝트/sakadu/docs'],
    },
  ],
  favs: [
    { path: '~', label: '홈', icon: 'house' },
    { path: '~/데스크탑', icon: 'desktop' },
    { path: '~/다운로드', icon: 'download' },
    { path: '~/문서', icon: 'doc' },
    { group: '프로젝트', open: true, items: [{ path: '~/프로젝트/sakadu', icon: 'folder' }, { path: '~/프로젝트/포트폴리오', icon: 'folder' }] },
  ],
  sidebar: true,
  insp: false,
  refs: [],
  search: { open: false, q: '', hot: 0, hits: [], ms: 0 },
  cardOff: null,
  roomy: false,
  dense: false,
  accent: 'blue',
  set: { standby: true, login: false, finderSvc: true, newWin: 'last' },
  scope: { usb: true, nas: false },
  recent: ['~/문서/회의록', '~/다운로드', '~/프로젝트/sakadu/src', '~/업무/2027 계획'],
  undo: [],
  clip: null,
  collapsed: {},
  renaming: null,
  toast: null,
  spec: false,
  specTab: 'spec',
  inspect: false,
  setTab: 'general',
  scale: 1,
};

const W = () => S.ws[S.wsi];
const LAYOUT_N = { '1': 1, '2h': 2, '2v': 2, '3': 3, '4': 4 };
const LAYOUT_NAME = { '1': '1칸', '2h': '2칸 좌우', '2v': '2칸 위아래', '3': '3칸', '4': '4칸' };
const LAYOUT_ICON = { '1': 'l1', '2h': 'l2h', '2v': 'l2v', '3': 'l3', '4': 'l4' };
function panesShown() {
  const w = W();
  const n = LAYOUT_N[w.layout];
  while (w.panes.length < n) w.panes.push({ tabs: [mkTab(null)], cur: 0 });
  if (w.active >= n) w.active = 0;
  return w.panes.slice(0, n);
}
const AP = () => W().active;
const paneAt = (i = AP()) => W().panes[i];
const tabOf = (p) => p.tabs[p.cur];
const curTab = () => tabOf(paneAt());
const node = (path) => FS.byPath.get(path);
const nodeOf = (t) => (t.start ? null : node(t.path));
const displayName = (n) => (n === FS.home ? '홈' : n.name);
const pathText = (n) => FS.crumbs(n).map(displayName).join(' › ');
const tabLabel = (t) => (t.start ? '새 탭' : nodeOf(t) ? displayName(nodeOf(t)) : '없는 폴더');
const tabTitle = (t) => (t.start ? '새 탭' : nodeOf(t) ? pathText(nodeOf(t)) : t.path);
function nasRootOf(n) {
  let c = n;
  while (c) { if (c.type === 'nas') return c; c = c.parent; }
  return null;
}
function readOnly(n) {
  if (!n) return true;
  if (FS.isInsideZip(n)) return true;
  const nas = nasRootOf(n);
  return !!(nas && nas.offline);
}

function itemsOf(t) {
  const n = nodeOf(t);
  if (!n || !n.children) return [];
  let list = n.children.slice();
  const pq = parseQuery(t.filter);
  if (pq) list = list.filter((x) => matchGroup({ groups: pq.groups, pathMode: false }, x));
  const { key, asc } = t.sort;
  const byName = (a, b) => a.name.localeCompare(b.name, 'ko', { numeric: true });
  return list.sort((a, b) => {
    const fa = a.type === 'folder' ? 0 : 1, fb = b.type === 'folder' ? 0 : 1;
    if (fa !== fb) return fa - fb;
    let r = 0;
    if (key === 'date') r = (a.mtime || '').localeCompare(b.mtime || '');
    else if (key === 'size') r = (a.size || 0) - (b.size || 0);
    else if (key === 'kind') r = FS.kindOf(a).localeCompare(FS.kindOf(b), 'ko');
    if (r === 0) r = byName(a, b);
    return asc ? r : -r;
  });
}
const selItems = (t) => t.sel.map((id) => FS.byId.get(id)).filter(Boolean);

function statusText(t) {
  if (t.start) return '';
  const n = nodeOf(t);
  if (!n || !n.children) return '';
  const total = n.children.length;
  const shown = itemsOf(t).length;
  const sel = selItems(t);
  const base = t.filter ? `${total}개 중 ${shown}개 보임` : `${total}개`;
  if (!sel.length) return base;
  const bytes = sel.reduce((s, x) => s + (x.type === 'folder' ? 0 : x.size || 0), 0);
  return `${t.filter ? `${shown}개` : `${total}개`} 중 ${sel.length}개 선택${bytes ? ' · ' + fmtBytes(bytes) : ''}`;
}

function addRecent(path) {
  if (!path || path === '~') return;
  S.recent = [path, ...S.recent.filter((p) => p !== path)].slice(0, 8);
}

// ── 이동 ───────────────────────────────────────────────
function go(t, path, { push = true, select = null } = {}) {
  const n = node(path);
  if (!n) { toast('그 폴더를 찾을 수 없어요'); return false; }
  if (push && !t.start && t.path && t.path !== path) { t.hist.push(t.path); t.fwd = []; }
  t.path = path;
  t.start = false;
  t.filter = '';
  t.sel = [];
  t.anchor = null;
  if (select) {
    const s = node(select);
    if (s && s.parent === n) { t.sel = [s.id]; t.anchor = s.id; }
  }
  S.renaming = null;
  S.cardOff = null;
  addRecent(path);
  return true;
}
function openPath(path, i = AP()) {
  const n = node(path);
  if (!n) return toast('그 위치를 찾을 수 없어요');
  const t = tabOf(paneAt(i));
  if (n.type === 'folder' || n.type === 'zip' || n.type === 'drive' || n.type === 'nas') go(t, path);
  else go(t, n.parent.path, { select: path });
  render();
}
function openItem(n, i = AP()) {
  if (n.type === 'folder' || n.type === 'zip' || n.type === 'drive' || n.type === 'nas') {
    go(tabOf(paneAt(i)), n.path);
    render();
  } else if (n.type === 'app') toast(`${n.name.replace(/\.app$/, '')}을(를) 열어요`);
  else toast(`기본 앱으로 열어요: ${n.name}`);
}
function back() {
  const t = curTab();
  if (!t.hist.length) return;
  const from = t.path;
  const to = t.hist.pop();
  t.fwd.push(from);
  go(t, to, { push: false, select: from });
  render();
}
function forward() {
  const t = curTab();
  if (!t.fwd.length) return;
  const to = t.fwd.pop();
  t.hist.push(t.path);
  go(t, to, { push: false });
  render();
}
function up() {
  const t = curTab();
  const n = nodeOf(t);
  if (!n || !n.parent) return;
  const target = n === FS.home ? null : n.parent;
  if (!target || !FS.byPath.get(target.path)) return;
  go(t, target.path, { select: n.path });
  render();
}

// 이름이 바뀌거나 옮겨진 폴더를 가리키던 곳을 고친다
function remapPaths(from, to) {
  const fix = (p) => (p === from ? to : p && p.startsWith(from + '/') ? to + p.slice(from.length) : p);
  for (const w of S.ws) {
    for (const p of w.panes) for (const t of p.tabs) { t.path = fix(t.path); t.hist = t.hist.map(fix); t.fwd = t.fwd.map(fix); }
    w.pinned = w.pinned.map(fix);
  }
  S.recent = S.recent.map(fix);
  for (const f of S.favs) { if (f.path) f.path = fix(f.path); for (const it of f.items || []) it.path = fix(it.path); }
}
// 지워진 폴더를 보던 탭은 남아 있는 위 폴더로
function fixTabs() {
  for (const w of S.ws) for (const p of w.panes) for (const t of p.tabs) {
    if (t.start || node(t.path)) continue;
    let path = t.path;
    while (path && !node(path)) path = path.includes('/') ? path.slice(0, path.lastIndexOf('/')) : null;
    t.path = path || '~';
    t.sel = [];
  }
}

// ── 그리기: 창 ─────────────────────────────────────────
const traffic = () => '<div class="traffic" aria-hidden="true"><i></i><i></i><i></i></div>';

// 섞어 고르기: 탭 모양, 보기 단추 자리
const TAB_STYLES = [['equal', '같은 너비'], ['chip', '칩'], ['line', '밑줄'], ['track', '캡슐 묶음'], ['folder', '이어진 탭']];
const VIEW_AT = [['toolbar', '도구 막대'], ['pane', '칸 머리'], ['bar', '칸 아래 막대'], ['slider', '막대 하나로'], ['pop', '누르면 조절바']];
// 조절바 여섯 칸: 간단히, 목록, 아이콘 작게·보통·크게·아주 크게
const VSTOPS = [
  { view: 'compact', name: '간단히' }, { view: 'list', name: '목록' },
  { view: 'icon', size: 56, name: '아이콘 · 작게' }, { view: 'icon', size: 80, name: '아이콘 · 보통' },
  { view: 'icon', size: 112, name: '아이콘 · 크게' }, { view: 'icon', size: 144, name: '아이콘 · 아주 크게' },
];
const pStop = (t) => {
  if (t.view === 'compact') return 0;
  if (t.view === 'list') return 1;
  let best = 2;
  for (let k = 2; k < VSTOPS.length; k++) if (Math.abs(VSTOPS[k].size - t.iconSize) < Math.abs(VSTOPS[best].size - t.iconSize)) best = k;
  return best;
};
const viewPopBtn = (t, i) => `<button class="vbtn" data-act="vpop" data-pane="${i}" aria-expanded="${OV.menu?.from === 'vpop' && OV.menu.pane === i}" title="보기: ${VSTOPS[pStop(t)].name} (⌘− ⌘+)" aria-label="보기 방식과 크기" aria-haspopup="dialog" ${t.start ? 'disabled' : ''}>${icon(VIEW_IC[t.view])}</button>`;
function vpopInner(t, i) {
  const k = pStop(t);
  const p = k / (VSTOPS.length - 1);
  const ticks = VSTOPS.map((_, j) => `<i style="left:${(j / (VSTOPS.length - 1)) * 100}%"></i>`).join('');
  return `${icon('compact', 's')}<div class="vp-track" style="--p:${p}"><span class="vp-rail"></span><span class="vp-fill"></span><span class="vp-ticks">${ticks}</span><span class="vp-knob"></span>
    <input type="range" class="vpop-range" min="0" max="${VSTOPS.length - 1}" step="1" value="${k}" data-pane="${i}" aria-label="보기 방식과 크기" aria-valuetext="${VSTOPS[k].name}" title="${VSTOPS[k].name}"></div>${icon('grid')}`;
}
function openVPop(btn) {
  const i = +btn.dataset.pane;
  if (i !== AP()) setActive(i);
  const t = tabOf(paneAt(i));
  if (t.start) return;
  closeMenu();
  const el = document.createElement('div');
  el.className = 'menu vpop';
  el.setAttribute('role', 'dialog');
  el.setAttribute('aria-label', '보기 방식과 크기');
  el.innerHTML = vpopInner(t, i);
  $('#layer').append(el);
  const r = btn.getBoundingClientRect();
  const h = el.getBoundingClientRect().height;
  const below = r.top < innerHeight / 2;
  placeFloating(el, r.right + 8, below ? r.bottom + 6 : r.top - h - 6, true);
  OV.menu = { el, items: [], from: 'vpop', pane: i };
  btn.setAttribute('aria-expanded', 'true');
  // 키보드로 움직일 때만 포커스 테두리 (열자마자 굵은 테두리가 뜨지 않게)
  el.addEventListener('keydown', () => el.querySelector('.vp-track').classList.add('kb'));
  setTimeout(() => el.querySelector('input').focus(), 0);
}
// 한 칸씩 바꾸기 (조절바 · ⌘− ⌘+ 공용)
function applyStop(i, k) {
  const t = tabOf(paneAt(i));
  if (t.start) return;
  k = Math.max(0, Math.min(VSTOPS.length - 1, k));
  const st = VSTOPS[k];
  if (st.size) t.iconSize = st.size;
  const body = $(`#win .pane-body[data-pane="${i}"]`);
  if (st.view !== t.view) {
    t.view = st.view;
    if (body) body.innerHTML = bodyHTML(t, i);
    renderToolbar();
    placeCard();
  } else {
    const grid = body?.querySelector('.icons');
    if (grid) { grid.style.setProperty('--thumb', t.iconSize + 'px'); grid.style.setProperty('--tile-w', t.iconSize + 32 + 'px'); }
  }
  const b = $(`#win .vbtn[data-pane="${i}"]`);
  if (b) b.outerHTML = viewPopBtn(t, i);
  const pop = OV.menu?.from === 'vpop' && OV.menu.pane === i ? OV.menu.el : null;
  if (pop) {
    const inp = pop.querySelector('input');
    const hadFocus = document.activeElement === inp;
    const keep = inp.value;
    pop.querySelector('.vp-track').style.setProperty('--p', k / (VSTOPS.length - 1));
    if (+keep !== k) inp.value = k;
    inp.setAttribute('aria-valuetext', st.name);
    inp.title = st.name;
    if (hadFocus) inp.focus();
  }
}
// 막대 칸: 0 간단히, 1 목록, 2~8 아이콘 48~144
const vStop = (t) => (t.view === 'compact' ? 0 : t.view === 'list' ? 1 : 2 + Math.round((t.iconSize - 48) / 16));
const vStopName = (k) => (k === 0 ? '간단히' : k === 1 ? '목록' : '아이콘');
const viewSlider = (t, i) => {
  const k = vStop(t);
  return `<span class="vslide" title="보기: ${vStopName(k)} (⌘1·⌘2·⌘3)"><span class="vs-name">${vStopName(k)}</span>${icon('compact', 's')}<input type="range" min="0" max="8" step="1" value="${k}" data-pane="${i}" class="viewslide" aria-label="보기 방식과 크기" aria-valuetext="${vStopName(k)}" ${t.start ? 'disabled' : ''}>${icon('sizeL', 's')}</span>`;
};
const tabStyle = () => S.tabStyle || (S.dir === 'a' ? 'equal' : 'chip');
const viewAt = () => S.viewAt || (S.dir === 'a' ? 'toolbar' : 'pane');
const VIEW_IC = { icon: 'grid', list: 'list', compact: 'compact' };
const viewSeg = (t, i, cls = 'group') => {
  const v = (k, ic, label) => `<button data-act="view" data-v="${k}" ${i == null ? '' : `data-pane="${i}"`} aria-pressed="${!t.start && t.view === k}" title="${label}" aria-label="${label}" ${t.start ? 'disabled' : ''}>${icon(ic, cls === 'vseg' ? 's' : '')}</button>`;
  return `<div class="${cls}" role="group" aria-label="보기 방식">${v('icon', 'grid', '아이콘 (⌘1)')}${v('list', 'list', '목록 (⌘2)')}${v('compact', 'compact', '간단히 (⌘3)')}</div>`;
};
const viewMenuBtn = (t, i) => `<button class="tool" data-act="viewMenu" data-pane="${i}" title="보기 방식" aria-label="보기 방식" ${t.start ? 'disabled' : ''}>${icon(VIEW_IC[t.view])}${icon('chevD', 's')}</button>`;

function render() {
  const win = $('#win');
  win.dataset.dir = S.dir;
  win.dataset.tabs = tabStyle();
  win.dataset.viewat = viewAt();
  win.classList.toggle('roomy', S.roomy);
  win.classList.toggle('dense', S.dense);
  panesShown();
  win.innerHTML = S.dir === 'a' ? shellA() : shellB();
  renderPanes();
  if (S.insp) renderInsp();
  placeCard();
  renderToast();
  syncReview();
  if (S.spec) renderSpec();
  if (S.renaming) {
    const r = $('#win .rename');
    if (r) { r.focus(); const dot = r.value.lastIndexOf('.'); r.setSelectionRange(0, dot > 0 ? dot : r.value.length); }
  } else focusSink();
}

function shellA() {
  const side = S.sidebar
    ? `<div class="a-side"><div class="a-sb"><div class="sb-top">${traffic()}</div>${wsSwitch()}<div class="sb-body" id="sbbody">${sidebarBody()}</div></div></div>`
    : '';
  return `${side}<section class="content">${toolbar()}<div class="content-row"><div class="panes layout-${W().layout}" id="panes"></div>${S.insp ? '<aside class="insp" id="insp" aria-label="미리 보기"></aside>' : ''}</div></section>`;
}
function shellB() {
  const side = S.sidebar
    ? `<aside class="b-side"><div class="b-top">${traffic()}</div><div class="b-cols"><nav class="rail" aria-label="작업 공간">${railHTML()}</nav><div class="b-sb"><div class="sb-body" id="sbbody">${sidebarBody()}</div></div></div></aside>`
    : '';
  return `${side}<section class="content">${toolbar()}<div class="content-row"><div class="panes layout-${W().layout}" id="panes"></div>${S.insp ? '<aside class="insp" id="insp" aria-label="미리 보기"></aside>' : ''}</div></section>`;
}

function wsSwitch() {
  const w = W();
  return `<button class="ws-switch" data-act="wsMenu" title="작업 공간 바꾸기 (⌃1~9)"><span class="ws-tile" style="--ws:${w.color}">${icon(w.glyph)}</span><span class="name ell">${esc(w.name)}</span>${icon('chevD', 's')}</button>`;
}
function railHTML() {
  const tiles = S.ws.map((w, k) => `<button class="rail-tile ${k === S.wsi ? 'on' : ''}" style="--ws:${w.color}" data-act="ws" data-i="${k}" title="${esc(w.name)} (⌃${k + 1})" aria-pressed="${k === S.wsi}">${icon(w.glyph)}</button>`).join('');
  return `${tiles}<button class="rail-tile add" data-act="wsAdd" title="새 작업 공간">${icon('plus')}</button><div class="spacer"></div><button class="gear" data-act="settings" title="설정 (⌘,)">${icon('gear')}</button>`;
}

function toolbar() {
  const t = curTab();
  const n = nodeOf(t);
  const navBack = `<button data-act="back" title="뒤로 (⌘[)" aria-label="뒤로" ${t.hist.length ? '' : 'disabled'}>${icon('chevL')}</button>`;
  const navFwd = `<button data-act="fwd" title="앞으로 (⌘])" aria-label="앞으로" ${t.fwd.length ? '' : 'disabled'}>${icon('chevR')}</button>`;
  const layoutBtn = `<div class="group"><button data-act="layoutMenu" title="화면 나누기 (⌥⌘1~5)" aria-label="화면 나누기" aria-haspopup="menu" aria-expanded="false">${icon(LAYOUT_ICON[W().layout])}</button></div>`;
  const inspBtn = `<div class="group"><button data-act="toggleInsp" aria-pressed="${S.insp}" title="미리 보기 (⇧⌘P)" aria-label="미리 보기">${icon('inspector')}</button></div>`;
  const search = `<label class="search ${S.search.open ? 'open' : ''}">${icon('search')}<input id="q" type="text" placeholder="이름으로 찾기" value="${esc(S.search.q)}" autocomplete="off" spellcheck="false" aria-label="디스크 전체에서 이름으로 찾기 (⌘F)">${S.search.q ? `<button class="clear" data-act="searchClear" aria-label="지우기">${icon('x', 's')}</button>` : ''}</label>`;
  const lead = S.sidebar ? '' : `${traffic()}<div class="group"><button data-act="toggleSidebar" title="사이드바 보기 (⌃⌘S)" aria-label="사이드바 보기">${icon('sidebar')}</button></div>`;
  if (S.dir === 'a') {
    const title = t.start ? '새 탭' : n ? displayName(n) : '';
    return `<div class="toolbar">${lead}<div class="group">${navBack}${navFwd}</div><div class="tb-title ell"><b class="ell">${esc(title)}</b></div><div class="spacer"></div>${viewAt() === 'toolbar' ? viewSeg(t) : ''}${layoutBtn}${inspBtn}${search}</div>`;
  }
  const navUp = `<button data-act="up" title="위 폴더 (⌘↑)" aria-label="위 폴더" ${n && n !== FS.home && n.parent ? '' : 'disabled'}>${icon('chevU')}</button>`;
  return `<div class="toolbar">${lead ? `<div style="display:flex;gap:var(--sp-s);align-items:center;padding-left:var(--sp-l)">${lead}</div>` : ''}<div class="group">${navBack}${navFwd}${navUp}</div><div class="spacer"></div>${viewAt() === 'toolbar' ? viewSeg(t) : ''}${layoutBtn}${inspBtn}${search}</div>`;
}
function renderToolbar() {
  const tb = $('#win .toolbar');
  if (tb) tb.outerHTML = toolbar();
}

// ── 사이드바 ───────────────────────────────────────────
function sbIcon(n) {
  if (n === FS.home) return 'house';
  if (n.type === 'drive') return n.external ? 'usb' : 'hdd';
  if (n.type === 'nas') return 'nas';
  if (n.type === 'folder') {
    const m = { 다운로드: 'download', 데스크탑: 'desktop', 문서: 'doc', 사진: 'photo', 제주살이: 'photo', '응용 프로그램': 'apps' };
    return m[n.name] || 'folder';
  }
  return 'doc';
}
function sbRow(path, { label, ic, cls = '', trail = '' } = {}) {
  const n = node(path);
  if (!n) return '';
  const t = curTab();
  const cur = !t.start && t.path === path;
  return `<div class="sb-row ${cur ? 'cur' : ''} ${cls}" data-act="open" data-path="${esc(path)}" title="${esc(pathText(n))}">${icon(ic || sbIcon(n))}<span class="lab ell">${esc(label || displayName(n))}</span>${trail}</div>`;
}
function section(key, title, body) {
  const closed = S.collapsed[key];
  return `<div class="sb-h"><span>${esc(title)}</span><button data-act="secToggle" data-key="${key}" aria-label="${closed ? '보기' : '숨기기'}">${icon(closed ? 'chevR' : 'chevD', 's')}</button></div>${closed ? '' : body}`;
}
function favRows() {
  return S.favs.map((f, gi) => {
    if (!f.group) return sbRow(f.path, { label: f.label, ic: f.icon });
    const head = `<div class="sb-row" data-act="favGroup" data-i="${gi}"><span class="disc ${f.open ? 'open' : ''}">${icon('chevR', 's')}</span><span class="lab ell" style="font:var(--t-strong)">${esc(f.group)}</span></div>`;
    return head + (f.open ? f.items.map((it) => sbRow(it.path, { ic: it.icon, cls: 'child' })).join('') : '');
  }).join('');
}
function placeRows() {
  return FS.roots.map((d) => {
    let trail = '';
    if (d.type === 'drive') {
      const pct = Math.round((d.used / d.total) * 100);
      trail = `<span class="trail" title="${fmtBytes(d.total - d.used)} 남음 · ${fmtBytes(d.total)}"><span class="usage"><i style="width:${pct}%"></i></span>${d.external ? `<button class="mini" data-act="eject" data-path="${esc(d.path)}" aria-label="꺼내기">${icon('eject', 's')}</button>` : ''}</span>`;
    } else if (d.type === 'nas' && d.offline) {
      trail = `<span class="trail" title="연결 끊김">${icon('offline', 's')}</span>`;
    }
    return sbRow(d.path, { trail, label: d.name === 'Macintosh HD' ? 'Macintosh HD' : d.name });
  }).join('');
}
function sidebarBody() {
  if (S.search.open) return resultsPanel();
  const w = W();
  const pins = w.pinned.map((p) => sbRow(p)).join('') || '<div class="sb-row faint t-small">⌃⌘T로 지금 폴더를 고정해요</div>';
  if (S.dir === 'a') {
    return `<div class="sb-scroll">${section('pinned', '고정한 곳', pins)}${section('favs', '즐겨찾기 · 모든 공간', favRows())}${section('places', '위치', placeRows())}</div>`;
  }
  return `<div class="ws-head"><b class="ell">${esc(w.name)}</b><button class="icon-btn" data-act="wsMenu" aria-label="작업 공간 메뉴">${icon('more')}</button></div><div class="sb-scroll col">${pins}<div class="fill"></div><div class="sb-split"></div>${section('favs', '모든 공간', favRows())}${section('places', '위치', placeRows())}</div>`;
}
function renderSidebar() {
  const sb = $('#sbbody');
  if (sb) sb.innerHTML = sidebarBody();
}

// ── 검색 결과 ──────────────────────────────────────────
function searchPool() {
  return FS.all().filter((n) => {
    if (!n.path) return false;
    const inHome = n.path === '~' || n.path.startsWith('~/');
    const inApps = n.path.startsWith('/응용 프로그램');
    const inUsb = S.scope.usb && n.path.startsWith('/Volumes/SAKADU USB');
    const nas = nasRootOf(n);
    const inNas = S.scope.nas && nas && !nas.offline;
    if (!(inHome || inApps || inUsb || inNas)) return false;
    const z = FS.isInsideZip(n);
    return !z || z === n;
  });
}
function runSearch() {
  const s = S.search;
  const pq = parseQuery(s.q);
  s.hot = 0;
  if (!pq) { s.hits = []; return; }
  const t0 = performance.now();
  const hits = searchPool().filter((n) => matchGroup(pq, n));
  const first = pq.groups[0][0];
  hits.sort((a, b) => {
    const pa = termAt(a.name, first) === 0 ? 0 : 1, pb = termAt(b.name, first) === 0 ? 0 : 1;
    if (pa !== pb) return pa - pb;
    const fa = a.type === 'folder' ? 0 : 1, fb = b.type === 'folder' ? 0 : 1;
    if (fa !== fb) return fa - fb;
    return a.path.length - b.path.length;
  });
  s.hits = hits.slice(0, 200);
  s.ms = performance.now() - t0;
}
function scopeText() {
  const parts = ['홈', '응용 프로그램'];
  if (S.scope.usb) parts.push('SAKADU USB');
  if (S.scope.nas) parts.push('팀 NAS');
  return parts.join(' · ');
}
function resultsPanel() {
  const s = S.search;
  const pq = parseQuery(s.q);
  let body;
  if (!pq) {
    body = `<div class="res-help"><p>몇 글자만 치면 바로 나와요. 결과는 여기 남아서 하나씩 열어 볼 수 있어요.</p><p><code>견적 2026</code> 띄어 쓰면 모두 포함<br><code>견적 | 계약서</code> 둘 중 하나<br><code>사진/</code> 끝에 /를 붙이면 경로로<br><code>ㅎㄹㅅ</code> 초성으로도</p></div>`;
  } else if (!s.hits.length) {
    body = `<div class="res-help"><p>‘${esc(s.q)}’와 맞는 이름이 없어요.</p></div>`;
  } else {
    body = `<div class="res-list" id="reslist">${s.hits.map((n, i) => `<div class="res ${i === s.hot ? 'hot' : ''}" data-act="openHit" data-i="${i}" title="${esc(pathText(n))}">${fileIcon(n)}<div class="txt"><b class="ell">${hl(n.name, pq)}</b><span class="ell">${esc(n.parent ? pathText(n.parent) : '')}</span></div></div>`).join('')}</div>`;
  }
  const head = pq ? `결과 ${s.hits.length}개` : '디스크 전체에서 찾기';
  const foot = `<span class="ell">찾는 곳: ${scopeText()}</span>${pq ? `<span class="ms">${s.ms < 1 ? '1ms 안' : Math.round(s.ms) + 'ms'}</span>` : ''}`;
  return `<div class="results"><div class="res-head"><span class="t-label">${head}</span><button class="icon-btn" data-act="searchClose" title="닫기 (Esc)" aria-label="검색 닫기">${icon('x')}</button></div>${body}<div class="res-foot">${foot}</div></div>`;
}
function openSearch() {
  const wasHidden = !S.sidebar;
  S.search.open = true;
  if (wasHidden) S.sidebar = true;
  if (wasHidden || !$('#win .results')) render();
  const q = $('#q');
  if (q) { q.focus(); q.select(); }
}
function closeSearch() {
  S.search = { open: false, q: '', hot: 0, hits: [], ms: 0 };
  render();
}
function openHit(i, keepFocus = false) {
  const n = S.search.hits[i];
  if (!n) return;
  S.search.hot = i;
  openPath(n.path);
  if (keepFocus) { const q = $('#q'); if (q) { q.focus(); q.setSelectionRange(q.value.length, q.value.length); } }
  $('#reslist .res.hot')?.scrollIntoView({ block: 'nearest' });
}

// ── 칸 ─────────────────────────────────────────────────
function renderPanes() {
  const el = $('#panes');
  if (!el) return;
  el.innerHTML = panesShown().map((p, i) => paneHTML(p, i)).join('');
}
function renderPane(i) {
  const el = $(`#win .pane[data-pane="${i}"]`);
  if (el) el.outerHTML = paneHTML(paneAt(i), i);
}
function paneHTML(p, i) {
  const t = tabOf(p);
  const on = i === AP();
  const head = tabsHTML(p, i);
  const path = S.dir === 'b' ? pathRowB(t, i) : '';
  const foot = S.dir === 'a' ? pathbarA(t, i) : '';
  return `<div class="pane ${on ? 'on' : ''}" data-pane="${i}">${head}${path}<div class="pane-body" data-pane="${i}">${bodyHTML(t, i)}</div>${foot}</div>`;
}
function tabsHTML(p, i) {
  const tabs = p.tabs.map((t, k) => {
    const x = `<button class="x" data-act="closeTab" data-pane="${i}" data-tab="${k}" aria-label="탭 닫기" title="탭 닫기 (⌘W)">${icon('x', 's')}</button>`;
    const lab = `<span class="lab ell">${esc(tabLabel(t))}</span>`;
    return `<div class="tab ${k === p.cur ? 'cur' : ''}" draggable="true" data-act="tab" data-pane="${i}" data-tab="${k}" title="${esc(tabTitle(t))}">${tabStyle() === 'equal' ? x + lab : lab + x}</div>`;
  }).join('');
  const count = S.dir === 'b' ? `<span class="count num">${esc(statusText(tabOf(p)))}</span>` : '';
  const vbtn = S.dir === 'a' && viewAt() === 'pane' ? viewMenuBtn(tabOf(p), i) : '';
  return `<div class="tabs" data-pane="${i}">${tabStyle() === 'track' ? `<div class="tab-track">${tabs}</div>` : tabs}<button class="tab-add" data-act="newTab" data-pane="${i}" title="새 탭 (⌘T)" aria-label="새 탭">${icon('plus')}</button>${count}${vbtn}</div>`;
}
function crumbsHTML(t, i, withIcons) {
  if (t.start) return `<span class="crumb"><span class="lab">새 탭</span></span>`;
  const n = nodeOf(t);
  if (!n) return '';
  return FS.crumbs(n).map((c) => `<button class="crumb" data-act="crumb" data-pane="${i}" data-path="${esc(c.path)}">${withIcons ? fileIcon(c) : ''}<span class="lab">${esc(displayName(c))}</span></button>`).join(`<span class="crumb-sep">${icon('chevR', 's')}</span>`);
}
function filterChip(t, i) {
  return `<span class="chip filter-wrap ${t.filter ? 'on' : ''}">${icon('filter', 's')}<input class="filter" data-pane="${i}" value="${esc(t.filter)}" aria-label="지금 폴더에서 걸러 보기 (그냥 치세요, Esc로 해제)" autocomplete="off" spellcheck="false"></span>`;
}
function roChip(t) {
  const n = nodeOf(t);
  if (n && FS.isInsideZip(n)) return `<span class="chip gray" title="압축 파일 안은 읽기만 해요">${icon('lock', 's')}읽기 전용</span>`;
  return '';
}
function pathRowB(t, i) {
  const n = nodeOf(t);
  const pinned = n && W().pinned.includes(n.path);
  return `<div class="path"><div class="crumbs">${crumbsHTML(t, i, false)}</div>${filterChip(t, i)}${roChip(t)}${viewAt() === 'pane' ? viewMenuBtn(t, i) : viewAt() === 'bar' ? viewSeg(t, i, 'vseg') : viewAt() === 'slider' ? viewSlider(t, i) : viewAt() === 'pop' ? viewPopBtn(t, i) : ''}<button class="tool ${pinned ? 'on' : ''}" data-act="pinHere" data-pane="${i}" title="이 공간에 고정 (⌃⌘T)" aria-label="이 공간에 고정" aria-pressed="${!!pinned}">${icon('pin')}</button></div>`;
}
function pathbarA(t, i) {
  const zoom = viewAt() === 'slider' ? viewSlider(t, i) : viewAt() === 'pop' ? viewPopBtn(t, i) : t.view === 'icon' && !t.start
    ? `<span class="zoom">${icon('sizeS', 's')}<input type="range" min="48" max="144" step="16" value="${t.iconSize}" data-pane="${i}" class="iconsize" aria-label="아이콘 크기">${icon('sizeL', 's')}</span>`
    : '';
  return `<div class="pathbar"><div class="crumbs">${crumbsHTML(t, i, true)}</div>${filterChip(t, i)}${roChip(t)}${viewAt() === 'bar' ? viewSeg(t, i, 'vseg') : ''}${zoom}<span class="status num">${esc(statusText(t))}</span></div>`;
}

function bodyHTML(t, i) {
  if (t.start) return startHTML();
  const n = nodeOf(t);
  if (!n) return '<div class="empty">폴더를 찾을 수 없어요</div>';
  let pre = '';
  const nas = nasRootOf(n);
  if (nas && nas.offline) pre = `<div class="banner">${icon('offline')}<span>${esc(nas.name)}에 연결할 수 없어요. ${esc(nas.lastSeen)}에 본 목록이에요.</span><button class="btn" data-act="reconnect" data-path="${esc(nas.path)}">다시 연결</button></div>`;
  const items = itemsOf(t);
  if (!items.length) return pre + `<div class="empty">${t.filter ? `‘${esc(t.filter)}’와 맞는 항목이 없어요` : '폴더가 비어 있어요'}</div>`;
  if (t.view === 'icon') return pre + `<div class="icons" style="--thumb:${t.iconSize}px;--tile-w:${t.iconSize + 32}px">${items.map((x) => tileHTML(x, t, i)).join('')}</div>`;
  if (t.view === 'compact') return pre + `<div class="compact">${items.map((x) => crowHTML(x, t, i)).join('')}</div>`;
  const th = (key, label, cls = '') => {
    const on = t.sort.key === key;
    return `<button class="th ${cls} ${on ? 'sorted' : ''}" data-act="sort" data-key="${key}" data-pane="${i}"><span>${label}</span>${on ? icon(t.sort.asc ? 'chevU' : 'chevD', 's') : ''}</button>`;
  };
  return pre + `<div class="thead">${th('name', '이름')}${th('date', '수정한 날짜', 'date')}${th('size', '크기', 'right')}${th('kind', '종류', 'kind')}</div><div class="rows">${items.map((x) => rowHTML(x, t, i)).join('')}</div>`;
}
const isRen = (x) => S.renaming && S.renaming.id === x.id;
const renInput = (x) => `<input class="rename" data-id="${x.id}" value="${esc(x.name)}" aria-label="새 이름" spellcheck="false">`;
const tagDot = (x) => (x.tag ? `<span class="tagdot" style="background:${x.tag}"></span>` : '');
function rowHTML(x, t, i) {
  const sel = t.sel.includes(x.id) ? 'sel' : '';
  const cut = S.clip && S.clip.cut && S.clip.ids.includes(x.id) ? 'cut' : '';
  return `<div class="row it ${sel} ${cut}" draggable="true" data-id="${x.id}" data-pane="${i}"><div class="name">${fileIcon(x)}${isRen(x) ? renInput(x) : `<span class="ell">${esc(x.name)}</span>`}${tagDot(x)}</div><div class="c date num">${fmtDate(x.mtime)}</div><div class="c right num">${fmtSize(x)}</div><div class="c kind">${esc(FS.kindOf(x))}</div></div>`;
}
function tileHTML(x, t, i) {
  const sel = t.sel.includes(x.id) ? 'sel' : '';
  const img = x.thumb ? `<img src="${x.thumb}" alt="" draggable="false">` : fileIcon(x);
  return `<div class="tile it ${sel}" draggable="true" data-id="${x.id}" data-pane="${i}" title="${esc(x.name)}"><div class="tile-img">${img}</div>${isRen(x) ? renInput(x) : `<div class="tile-name">${esc(x.name)}</div>`}</div>`;
}
function crowHTML(x, t, i) {
  const sel = t.sel.includes(x.id) ? 'sel' : '';
  return `<div class="crow it ${sel}" draggable="true" data-id="${x.id}" data-pane="${i}">${fileIcon(x)}${isRen(x) ? renInput(x) : `<span class="ell">${esc(x.name)}</span>`}${tagDot(x)}</div>`;
}
function startHTML() {
  const w = W();
  const card = (n) => `<button class="start-card" data-act="open" data-path="${esc(n.path)}">${fileIcon(n)}<span class="txt"><b class="ell">${esc(displayName(n))}</b><span class="ell">${esc(n.parent ? pathText(n.parent) : '')}</span></span></button>`;
  const pins = w.pinned.map(node).filter(Boolean).map(card).join('') || '<p class="faint t-small">아직 고정한 곳이 없어요</p>';
  const recent = S.recent.map(node).filter(Boolean).slice(0, 5).map((n) => sbRow(n.path, { ic: 'clock' })).join('');
  const drives = FS.roots.map((d) => {
    const sub = d.type === 'nas' ? (d.offline ? '연결 끊김' : '네트워크') : `${fmtBytes(d.total - d.used)} 남음 · ${fmtBytes(d.total)}`;
    const bar = d.type === 'drive' ? `<span class="usage"><i style="width:${Math.round((d.used / d.total) * 100)}%"></i></span>` : '';
    return `<button class="start-card" data-act="open" data-path="${esc(d.path)}">${fileIcon(d)}<span class="txt"><b class="ell">${esc(d.name)}</b><span class="ell">${sub}</span>${bar}</span></button>`;
  }).join('');
  return `<div class="start"><section><h3>고정한 곳</h3><div class="start-grid">${pins}</div></section><section><h3>최근 위치</h3><div class="start-list">${recent}</div></section><section><h3>위치</h3><div class="start-grid">${drives}</div></section></div>`;
}

// 선택만 바뀔 때는 칸을 다시 그리지 않는다 (두 번 누르기를 지키려고)
function refreshSelection(i = AP()) {
  const t = tabOf(paneAt(i));
  const el = $(`#win .pane[data-pane="${i}"]`);
  if (!el) return;
  for (const it of el.querySelectorAll('.it')) it.classList.toggle('sel', t.sel.includes(it.dataset.id));
  const st = el.querySelector('.status, .count');
  if (st) st.textContent = statusText(t);
  placeCard();
  if (S.insp) renderInsp();
}
function setActive(i) {
  if (i === AP()) return;
  W().active = i;
  for (const el of $$('#win .pane')) el.classList.toggle('on', +el.dataset.pane === i);
  renderToolbar();
  if (!S.search.open) renderSidebar();
  placeCard();
  if (S.insp) renderInsp();
}
function focusSink() {
  const a = document.activeElement;
  if (a && a !== document.body && !a.classList.contains('filter')) return;
  const f = $('#win .pane.on .filter');
  if (f && a !== f) f.focus({ preventScroll: true });
}

// ── 미리 보기 카드, 미리 보기 패널, 훑어보기 ───────────────
function mediaHTML(n, big = false) {
  const pk = FS.previewKind(n);
  if (n.thumb) return { cls: '', html: `<img src="${n.thumb}" alt="">` };
  if (pk === 'text') return { cls: '', html: `<pre>${esc(n.text || '')}</pre>` };
  if (pk === 'page') return { cls: 'page', html: `<img src="${pageSVG(n)}" alt="">` };
  return { cls: '', html: fileIcon(n), plain: true, big };
}
function previewable(n) {
  if (!n) return false;
  const pk = FS.previewKind(n);
  return !!n.thumb || pk === 'text' || pk === 'page';
}
function placeCard() {
  const host = $('#panes');
  if (!host) return;
  host.querySelector('.pcard')?.remove();
  if (S.insp || S.renaming) return;
  const i = AP();
  const t = curTab();
  if (t.start || t.sel.length !== 1) return;
  const n = FS.byId.get(t.sel[0]);
  if (!previewable(n) || S.cardOff === n.id) return;
  const ps = panesShown();
  const target = ps.length > 1 ? (i + 1) % ps.length : i;
  const pe = host.querySelector(`.pane[data-pane="${target}"]`);
  const body = pe?.querySelector('.pane-body');
  if (!pe || !body) return;
  const left = pe.offsetLeft, top = pe.offsetTop + body.offsetTop, w = pe.offsetWidth, h = body.offsetHeight;
  if (w < (target === i ? 600 : 312) || h < 260) return;
  const m = mediaHTML(n);
  host.insertAdjacentHTML('beforeend', `<div class="pcard" role="complementary" aria-label="미리 보기 카드"><div class="pmedia ${m.cls}">${m.html}</div><div class="pfoot"><div class="txt"><b class="ell">${esc(n.name)}</b><span class="ell">${esc(FS.kindOf(n))} · ${fmtSize(n)}</span></div><button class="icon-btn" data-act="quickLook" title="훑어보기 (Space)" aria-label="훑어보기">${icon('expand')}</button><button class="icon-btn" data-act="cardClose" title="닫기" aria-label="카드 닫기">${icon('x')}</button></div></div>`);
  const c = host.lastElementChild;
  c.style.right = host.clientWidth - (left + w) + SPL + 'px';
  c.style.bottom = host.clientHeight - (top + h) + SPL + 'px';
}

function renderInsp() {
  const el = $('#insp');
  if (!el) return;
  const t = curTab();
  const sel = selItems(t);
  const n = sel.length === 1 ? sel[0] : nodeOf(t);
  const refs = S.refs.map((id) => FS.byId.get(id)).filter(Boolean);
  const refsHTML = `<div class="refs"><h3>고정한 참고 파일</h3>${refs.length ? refs.map((r) => `<div class="sb-row" data-act="ref" data-id="${r.id}">${fileIcon(r)}<span class="lab ell">${esc(r.name)}</span></div>`).join('') : '<p>보면서 일할 파일을 여기에 고정해요.</p>'}</div>`;
  if (!n) { el.innerHTML = `<p class="dim t-small">고른 것이 없어요</p>${refsHTML}`; return; }
  if (sel.length > 1) {
    const bytes = sel.reduce((s, x) => s + (x.size || 0), 0);
    el.innerHTML = `<div class="insp-media">${fileIcon(sel[0])}</div><h2>${sel.length}개 항목</h2><div class="kind">합계 ${fmtBytes(bytes)}</div>${refsHTML}`;
    return;
  }
  const m = mediaHTML(n);
  const where = n.parent ? pathText(n.parent) : '—';
  const isFile = n.type !== 'folder' && n.type !== 'drive' && n.type !== 'nas';
  const pinnedRef = S.refs.includes(n.id);
  el.innerHTML = `<div class="insp-media ${m.cls}">${m.html}</div><h2 class="ell">${esc(displayName(n))}</h2><div class="kind">${esc(FS.kindOf(n))}${isFile ? ' · ' + fmtSize(n) : ''}</div>
    <dl><dt>종류</dt><dd>${esc(FS.kindOf(n))}</dd>${isFile ? `<dt>크기</dt><dd class="num">${fmtSize(n)}</dd>` : `<dt>항목</dt><dd class="num">${(n.children || []).length}개</dd>`}<dt>수정한 날짜</dt><dd>${fmtDate(n.mtime)}</dd><dt>위치</dt><dd>${esc(where)}</dd></dl>
    <div class="acts"><button class="btn" data-act="inspOpen">열기</button>${isFile ? `<button class="btn" data-act="inspPin">${icon('pin', 's')}${pinnedRef ? '고정 풀기' : '참고로 고정'}</button>` : ''}</div>${refsHTML}`;
}

const OV = { menu: null, sub: null, palette: null, ql: null, set: null, goto: null };
function quickLook() {
  const t = curTab();
  if (t.sel.length !== 1) return;
  closeQL();
  const layer = $('#layer');
  layer.insertAdjacentHTML('beforeend', '<div class="scrim dark" data-act="qlClose"></div><div class="ql" role="dialog" aria-label="훑어보기"></div>');
  OV.ql = layer.lastElementChild;
  fillQL();
}
function fillQL() {
  if (!OV.ql) return;
  const n = FS.byId.get(curTab().sel[0]);
  if (!n) return closeQL();
  const m = mediaHTML(n, true);
  OV.ql.innerHTML = `<div class="ql-bar">${traffic()}<span class="t ell">${esc(n.name)}</span><button class="btn" data-act="qlOpen">${n.type === 'folder' ? '열기' : '기본 앱으로 열기'}</button></div><div class="ql-body">${m.html}</div>`;
}
function closeQL() {
  if (!OV.ql) return;
  OV.ql.previousElementSibling?.remove();
  OV.ql.remove();
  OV.ql = null;
}

// ── 파일 작업 ──────────────────────────────────────────
let toastTimer = null;
function toast(msg, opts = {}) {
  S.toast = { msg, undo: !!opts.undo };
  renderToast();
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => { S.toast = null; renderToast(); }, opts.ms || 4000);
}
function renderToast() {
  $('#win .toast')?.remove();
  const c = $('#win .content');
  if (!S.toast || !c) return;
  c.insertAdjacentHTML('beforeend', `<div class="toast ${S.toast.undo ? '' : 'plain'}" role="status"><span>${esc(S.toast.msg)}</span>${S.toast.undo ? `<button class="act" data-act="undo">실행 취소 <kbd>⌘Z</kbd></button>` : ''}</div>`);
}
function guardWrite(t = curTab()) {
  const n = nodeOf(t);
  if (!n) return null;
  if (readOnly(n)) { toast(FS.isInsideZip(n) ? '압축 파일 안은 읽기만 해요' : '연결이 끊긴 곳에서는 바꿀 수 없어요'); return null; }
  return n;
}
function trashSelected() {
  const t = curTab();
  if (!guardWrite(t)) return;
  const items = selItems(t);
  if (!items.length) return;
  const rec = items.map((x) => ({ node: x, parent: x.parent, idx: x.parent.children.indexOf(x) }));
  for (const r of rec) r.parent.children.splice(r.parent.children.indexOf(r.node), 1);
  S.undo.push({ type: 'trash', rec });
  FS.index();
  fixTabs();
  t.sel = [];
  render();
  toast(items.length === 1 ? `휴지통으로 옮겼어요: ${items[0].name}` : `${items.length}개 항목을 휴지통으로 옮겼어요`, { undo: true });
}
function cloneNode(n, name) {
  const c = { ...n, id: 'c' + Math.random().toString(36).slice(2, 9), name: name || n.name };
  delete c.path; delete c.parent;
  if (n.children) c.children = n.children.map((k) => cloneNode(k));
  return c;
}
function freeName(folder, name) {
  const names = new Set(folder.children.map((c) => c.name));
  if (!names.has(name)) return name;
  const m = name.match(/^(.*?)(\.[^.]+)?$/);
  const base = m[1], ext = m[2] || '';
  for (let k = 1; ; k++) {
    const cand = `${base} 사본${k > 1 ? ' ' + k : ''}${ext}`;
    if (!names.has(cand)) return cand;
  }
}
function addNodes(folder, nodes, label) {
  folder.children.push(...nodes);
  S.undo.push({ type: 'add', nodes });
  FS.index();
  const t = curTab();
  if (nodeOf(t) === folder) { t.sel = nodes.map((x) => x.id); t.anchor = t.sel[0]; }
  render();
  if (label) toast(label, { undo: true });
}
function newFolder() {
  const t = curTab();
  const n = guardWrite(t);
  if (!n) return;
  const f = { id: 'c' + Math.random().toString(36).slice(2, 9), name: freeName(n, '무제 폴더'), type: 'folder', children: [], mtime: TODAY };
  if (f.name !== '무제 폴더') f.name = f.name.replace(' 사본', '');
  addNodes(n, [f]);
  startRename(f.id);
}
function duplicate() {
  const t = curTab();
  const n = guardWrite(t);
  if (!n) return;
  const items = selItems(t);
  if (!items.length) return;
  addNodes(n, items.map((x) => cloneNode(x, freeName(n, x.name))), `${items.length}개 항목을 복제했어요`);
}
function compress() {
  const t = curTab();
  const n = guardWrite(t);
  if (!n) return;
  const items = selItems(t);
  if (!items.length) return;
  const base = items.length === 1 ? items[0].name.replace(/\.[^.]+$/, '') : '아카이브';
  const size = Math.round(items.reduce((s, x) => s + (x.size || 4000), 0) * 0.62);
  const z = { id: 'c' + Math.random().toString(36).slice(2, 9), name: freeName(n, base + '.zip'), type: 'zip', ext: 'zip', size, mtime: TODAY, children: items.map((x) => cloneNode(x)) };
  addNodes(n, [z], `압축했어요: ${z.name}`);
}
function copySel(cut = false) {
  const t = curTab();
  const items = selItems(t);
  if (!items.length) return;
  S.clip = { ids: items.map((x) => x.id), cut };
  toast(`${items.length}개 항목을 복사했어요. 다른 폴더에서 ⌘V는 복사, ⌥⌘V는 옮기기예요`);
  renderPanes();
  placeCard();
}
function paste(move = false) {
  if (!S.clip) return toast('복사한 항목이 없어요');
  const t = curTab();
  const dest = guardWrite(t);
  if (!dest) return;
  const items = S.clip.ids.map((id) => FS.byId.get(id)).filter(Boolean);
  if (!items.length) return;
  if (move) return moveNodes(items, dest);
  addNodes(dest, items.map((x) => cloneNode(x, freeName(dest, x.name))), `${items.length}개 항목을 붙여 넣었어요`);
}
function moveNodes(items, dest, copy = false) {
  if (readOnly(dest)) return toast('그곳에는 넣을 수 없어요');
  if (items.some((x) => x === dest || (dest.path + '/').startsWith(x.path + '/'))) return toast('폴더를 자기 안으로 옮길 수 없어요');
  if (items.some((x) => readOnly(x.parent)) && !copy) copy = true;
  if (copy) return addNodes(dest, items.map((x) => cloneNode(x, freeName(dest, x.name))), `${items.length}개 항목을 복사했어요`);
  if (items.every((x) => x.parent === dest)) return;
  const rec = items.map((x) => ({ node: x, parent: x.parent, idx: x.parent.children.indexOf(x), from: x.path }));
  for (const r of rec) {
    r.parent.children.splice(r.parent.children.indexOf(r.node), 1);
    r.node.name = freeName(dest, r.node.name);
    dest.children.push(r.node);
  }
  FS.index();
  for (const r of rec) remapPaths(r.from, r.node.path);
  S.undo.push({ type: 'move', rec });
  S.clip = null;
  render();
  toast(`${items.length}개 항목을 ${displayName(dest)}(으)로 옮겼어요`, { undo: true });
}
function undo() {
  const u = S.undo.pop();
  if (!u) return toast('되돌릴 작업이 없어요');
  if (u.type === 'trash') for (const r of u.rec.slice().reverse()) r.parent.children.splice(r.idx, 0, r.node);
  if (u.type === 'add') for (const x of u.nodes) x.parent.children.splice(x.parent.children.indexOf(x), 1);
  if (u.type === 'rename') { const from = u.node.path; u.node.name = u.from; FS.index(); remapPaths(from, u.node.path); }
  if (u.type === 'move') {
    for (const r of u.rec.slice().reverse()) {
      const now = r.node.path;
      r.node.parent.children.splice(r.node.parent.children.indexOf(r.node), 1);
      r.parent.children.splice(r.idx, 0, r.node);
      FS.index();
      remapPaths(now, r.node.path);
    }
  }
  FS.index();
  fixTabs();
  render();
  toast('되돌렸어요');
}
function startRename(id) {
  const t = curTab();
  if (!guardWrite(t)) return;
  const n = FS.byId.get(id || t.sel[0]);
  if (!n) return;
  t.sel = [n.id];
  S.renaming = { id: n.id };
  render();
}
function commitRename(input) {
  if (!S.renaming) return;
  const n = FS.byId.get(S.renaming.id);
  S.renaming = null;
  const val = (input?.value || '').trim();
  if (n && val && val !== n.name) {
    if (n.parent.children.some((c) => c !== n && c.name === val)) {
      toast(`‘${val}’ 이름이 이미 있어요`);
    } else {
      const from = n.path, old = n.name;
      n.name = val;
      FS.index();
      remapPaths(from, n.path);
      S.undo.push({ type: 'rename', node: n, from: old });
    }
  }
  render();
}
function cancelRename() {
  S.renaming = null;
  render();
}
function copyPath() {
  const t = curTab();
  const items = selItems(t);
  const n = items[0] || nodeOf(t);
  if (!n) return;
  const p = n.path.replace(/^~/, '/Users/me');
  navigator.clipboard?.writeText(p).catch(() => {});
  toast(`경로를 복사했어요: ${p}`);
}
function togglePin() {
  const t = curTab();
  const items = selItems(t);
  const n = items.length === 1 ? items[0] : nodeOf(t);
  if (!n) return;
  const w = W();
  if (w.pinned.includes(n.path)) { w.pinned = w.pinned.filter((p) => p !== n.path); toast(`고정을 풀었어요: ${displayName(n)}`); }
  else { w.pinned.push(n.path); toast(`${w.name}에 고정했어요: ${displayName(n)}`); }
  render();
}

// ── 명령 ───────────────────────────────────────────────
function setView(v) {
  const t = curTab();
  if (t.start) return;
  t.view = v;
  render();
}
function setLayout(l) {
  W().layout = l;
  render();
}
function newTab(i = AP()) {
  const p = paneAt(i);
  p.tabs.splice(p.cur + 1, 0, mkTab(null));
  p.cur += 1;
  W().active = i;
  render();
}
function closeTab(i = AP(), k = paneAt(i).cur) {
  const p = paneAt(i);
  if (p.tabs.length === 1) p.tabs[0] = mkTab(null);
  else {
    p.tabs.splice(k, 1);
    if (p.cur >= p.tabs.length || p.cur > k) p.cur = Math.max(0, p.cur - 1);
  }
  render();
}
function cycleTab(d) {
  const p = paneAt();
  p.cur = (p.cur + d + p.tabs.length) % p.tabs.length;
  render();
}
function cyclePane(d) {
  const n = panesShown().length;
  W().active = (AP() + d + n) % n;
  render();
}
function switchWs(i) {
  if (!S.ws[i]) return;
  S.wsi = i;
  S.cardOff = null;
  render();
}
function addWs() {
  const k = S.ws.length;
  S.ws.push({ name: `작업 공간 ${k + 1}`, color: WS_COLORS[k % WS_COLORS.length], glyph: 'layers', layout: '1', active: 0, panes: [{ tabs: [mkTab(null)], cur: 0 }], pinned: [] });
  switchWs(k);
  toast('새 작업 공간을 만들었어요. 화면과 고정한 곳을 따로 기억해요');
}
function selectAll() {
  const t = curTab();
  t.sel = itemsOf(t).map((x) => x.id);
  refreshSelection();
}
function setTheme(theme, mode) {
  S.theme = theme;
  if (mode) S.themeMode = mode;
  localStorage.setItem('sk.theme', theme);
  document.documentElement.dataset.theme = theme;
  applyTokens(theme);
  applyAccent();
  render();
}
function applyAccent() {
  const r = document.documentElement.style;
  const a = ACCENTS[S.accent];
  if (!a) { applyTokens(S.theme); return; }
  r.setProperty('--c-accent', a);
  r.setProperty('--c-sel-fill', `color-mix(in srgb, ${a} 86%, black)`);
  r.setProperty('--c-accent-soft', `color-mix(in srgb, ${a} ${S.theme === 'dark' ? 28 : 16}%, var(--c-pane))`);
  r.setProperty('--c-chip', `color-mix(in srgb, ${a} ${S.theme === 'dark' ? 55 : 80}%, var(--c-text))`);
}

const COMMANDS = {
  newTab: { label: '새 탭', keys: '⌘T', run: () => newTab(), kw: '탭' },
  closeTab: { label: '탭 닫기', keys: '⌘W', run: () => closeTab() },
  newFolder: { label: '새 폴더', keys: '⇧⌘N', run: newFolder },
  open: { label: '열기', keys: '⌘O', run: () => { const n = selItems(curTab())[0]; if (n) openItem(n); }, pal: false },
  openDown: { label: '열기', keys: '⌘↓', run: () => { const n = selItems(curTab())[0]; if (n) openItem(n); }, pal: false },
  quickLook: { label: '훑어보기', keys: 'Space', run: quickLook },
  getInfo: { label: '정보 가져오기', keys: '⌘I', run: () => { S.insp = true; render(); } },
  trash: { label: '휴지통으로 이동', keys: '⌘⌫', run: trashSelected },
  find: { label: '디스크 전체에서 찾기', keys: '⌘F', run: openSearch, kw: '검색 search' },
  undo: { label: '실행 취소', keys: '⌘Z', run: undo, kw: '되돌리기' },
  copy: { label: '복사', keys: '⌘C', run: () => copySel(false), pal: false },
  paste: { label: '붙여넣기', keys: '⌘V', run: () => paste(false), pal: false },
  moveHere: { label: '여기로 옮기기', keys: '⌥⌘V', run: () => paste(true), pal: false },
  selectAll: { label: '모두 선택', keys: '⌘A', run: selectAll, pal: false },
  copyPath: { label: '경로 복사', keys: '⌥⌘C', run: copyPath },
  duplicate: { label: '복제', keys: '⌘D', run: duplicate, pal: false },
  rename: { label: '이름 변경', keys: '↩', run: () => startRename(), pal: false },
  viewIcon: { label: '아이콘으로 보기', keys: '⌘1', run: () => setView('icon'), check: () => curTab().view === 'icon' },
  viewList: { label: '목록으로 보기', keys: '⌘2', run: () => setView('list'), check: () => curTab().view === 'list' },
  viewCompact: { label: '간단히 보기', keys: '⌘3', run: () => setView('compact'), check: () => curTab().view === 'compact' },
  layout1: { label: '화면 1칸', keys: '⌥⌘1', run: () => setLayout('1'), check: () => W().layout === '1', kw: '나누기' },
  layout2h: { label: '화면 2칸 좌우', keys: '⌥⌘2', run: () => setLayout('2h'), check: () => W().layout === '2h', kw: '나누기' },
  layout2v: { label: '화면 2칸 위아래', keys: '⌥⌘3', run: () => setLayout('2v'), check: () => W().layout === '2v', kw: '나누기' },
  layout3: { label: '화면 3칸', keys: '⌥⌘4', run: () => setLayout('3'), check: () => W().layout === '3', kw: '나누기' },
  layout4: { label: '화면 4칸', keys: '⌥⌘5', run: () => setLayout('4'), check: () => W().layout === '4', kw: '나누기' },
  togglePreview: { label: () => (S.insp ? '미리 보기 숨기기' : '미리 보기 보기'), keys: '⇧⌘P', run: () => { S.insp = !S.insp; render(); } },
  toggleSidebar: { label: () => (S.sidebar ? '사이드바 숨기기' : '사이드바 보기'), keys: '⌃⌘S', run: () => { S.sidebar = !S.sidebar; if (!S.sidebar) S.search.open = false; render(); } },
  palette: { label: '명령 메뉴', keys: '⌘K', run: () => openPalette(), pal: false },
  back: { label: '뒤로', keys: '⌘[', run: back },
  fwd: { label: '앞으로', keys: '⌘]', run: forward },
  up: { label: '위 폴더', keys: '⌘↑', run: up },
  home: { label: '홈', keys: '⇧⌘H', run: () => openPath('~') },
  desktop: { label: '데스크탑', keys: '⇧⌘D', run: () => openPath('~/데스크탑') },
  downloads: { label: '다운로드', keys: '⌥⌘L', run: () => openPath('~/다운로드') },
  docs: { label: '문서', keys: '⇧⌘O', run: () => openPath('~/문서') },
  goto: { label: '폴더로 이동…', keys: '⇧⌘G', run: () => openGoto(), kw: '경로' },
  gotoL: { label: '경로 입력', keys: '⌘L', run: () => openGoto(), pal: false },
  nextPane: { label: '다음 칸', keys: 'Tab', run: () => cyclePane(1) },
  prevPane: { label: '이전 칸', keys: '⇧Tab', run: () => cyclePane(-1) },
  nextTab: { label: '다음 탭', keys: '⌃Tab', run: () => cycleTab(1) },
  prevTab: { label: '이전 탭', keys: '⌃⇧Tab', run: () => cycleTab(-1) },
  pin: { label: '이 공간에 고정', keys: '⌃⌘T', run: togglePin, kw: '즐겨찾기' },
  newWs: { label: '새 작업 공간…', run: addWs },
  settings: { label: '설정…', keys: '⌘,', run: () => openSettings() },
  theme: { label: '밝게·어둡게 바꾸기', run: () => setTheme(S.theme === 'dark' ? 'light' : 'dark', S.theme === 'dark' ? 'light' : 'dark'), kw: '다크 모드 테마' },
  viewBigger: { label: '크게 보기', keys: '⌘+', run: () => { const t = curTab(); if (!t.start) applyStop(AP(), pStop(t) + 1); }, kw: '확대 아이콘 크기' },
  viewSmaller: { label: '작게 보기', keys: '⌘−', run: () => { const t = curTab(); if (!t.start) applyStop(AP(), pStop(t) - 1); }, kw: '축소 아이콘 크기' },
  showHidden: { label: '숨긴 파일 보기', keys: '⇧⌘.', run: () => toast('시안의 폴더에는 숨긴 파일이 없어요') },
  keysHelp: { label: '단축키 보기', run: () => openSettings('keys') },
  standby: { label: '어디서든 찾기 (메뉴 막대)', keys: '⌥Space', run: () => openExtra() },
};
for (let k = 0; k < 9; k++) COMMANDS['ws' + (k + 1)] = { label: () => `작업 공간: ${S.ws[k]?.name || ''}`, keys: `⌃${k + 1}`, run: () => switchWs(k), pal: false, check: () => S.wsi === k };
const KEYMAP = {};
for (const [id, c] of Object.entries(COMMANDS)) if (c.keys) KEYMAP[c.keys] = id;
const CMD_IC = {
  newTab: 'plus', closeTab: 'x', newFolder: 'folder', quickLook: 'expand', getInfo: 'inspector', trash: 'trash', find: 'search', undo: 'undo', copyPath: 'doc',
  viewIcon: 'grid', viewList: 'list', viewCompact: 'compact', layout1: 'l1', layout2h: 'l2h', layout2v: 'l2v', layout3: 'l3', layout4: 'l4',
  togglePreview: 'inspector', toggleSidebar: 'sidebar', back: 'chevL', fwd: 'chevR', up: 'chevU', home: 'house', desktop: 'desktop', downloads: 'download', docs: 'doc',
  goto: 'folder', nextPane: 'layout', prevPane: 'layout', nextTab: 'layers', prevTab: 'layers', pin: 'pin', newWs: 'layers', settings: 'gear', theme: 'mark',
  showHidden: 'filter', viewBigger: 'sizeL', viewSmaller: 'sizeS', keysHelp: 'apps', standby: 'search',
};
const cmdLabel = (c) => (typeof c.label === 'function' ? c.label() : c.label);
function runCmd(id) {
  const c = COMMANDS[id];
  if (c) c.run();
}

// ── 메뉴 ───────────────────────────────────────────────
const SEP = '-';
const M = (cmd, extra = {}) => ({ cmd, ...extra });
const MENUS = {
  app: { label: 'Sakadu', items: () => [{ label: 'Sakadu에 관하여', run: () => toast('사카두 맥 화면 시안 · Windows 0.13.0 기능 기준') }, SEP, M('settings'), SEP, { label: '서비스', sub: [{ label: '사카두에서 열기', dis: true }] }, SEP, { label: 'Sakadu 가리기', keys: '⌘H', dis: true }, SEP, { label: 'Sakadu 종료', keys: '⌘Q', run: () => toast(S.set.standby ? '메뉴 막대에서 기다려요. ⌥Space로 다시 불러요' : '시안이라 끝나지 않아요') }] },
  file: { label: '파일', items: () => [{ label: '새 창', keys: '⌘N', dis: true }, M('newTab'), M('newFolder'), SEP, M('open'), M('quickLook'), M('getInfo'), SEP, M('duplicate'), { label: '압축하기', run: compress }, SEP, M('closeTab'), SEP, M('trash'), SEP, M('find')] },
  edit: { label: '편집', items: () => [M('undo'), { label: '실행 복귀', keys: '⇧⌘Z', dis: true }, SEP, M('copy'), M('paste'), M('moveHere'), M('selectAll'), SEP, M('copyPath'), M('rename')] },
  view: { label: '보기', items: () => [M('viewIcon'), M('viewList'), M('viewCompact'), SEP, M('viewBigger'), M('viewSmaller'), SEP, { label: '화면 나누기', sub: [M('layout1'), M('layout2h'), M('layout2v'), M('layout3'), M('layout4')] }, SEP, M('toggleSidebar'), M('togglePreview'), SEP, M('palette'), SEP, M('showHidden')] },
  go: { label: '이동', items: () => [M('back'), M('fwd'), M('up'), SEP, M('home'), M('desktop'), M('docs'), M('downloads'), SEP, M('goto'), SEP, M('nextPane'), M('prevPane'), M('nextTab'), M('prevTab')] },
  ws: { label: '작업 공간', items: () => [...S.ws.map((w, k) => ({ cmd: 'ws' + (k + 1), label: w.name, ws: w.color })), SEP, M('newWs'), M('pin'), SEP, { label: '작업 공간 설정…', run: () => openSettings('ws') }] },
  window: { label: '윈도우', items: () => [{ label: '최소화', keys: '⌘M', dis: true }, { label: '확대/축소', dis: true }, SEP, { label: '모두 앞으로 가져오기', dis: true }] },
  help: { label: '도움말', items: () => [{ label: '사카두 도움말', keys: '⇧⌘/', run: () => toast('도움말은 아직 시안에 없어요') }, M('keysHelp')] },
};
function resolve(it) {
  if (it === SEP || it.head || it.tags || it.html) return it;
  const c = it.cmd ? COMMANDS[it.cmd] : {};
  return {
    label: it.label || (c.label ? cmdLabel(c) : ''),
    keys: it.keys ?? c.keys,
    run: it.run || c.run,
    dis: typeof it.dis === 'function' ? it.dis() : it.dis,
    check: it.check ? it.check() : c.check ? c.check() : false,
    sub: it.sub,
    ws: it.ws,
  };
}
function menuHTML(items) {
  return items.map((raw, k) => {
    const it = resolve(raw);
    if (it === SEP) return '<div class="msep"></div>';
    if (it.head) return `<div class="mhead">${esc(it.head)}</div>`;
    if (it.html) return it.html;
    if (it.tags) return `<div class="mtags">${['#FF5F57', '#F5A524', '#F3D13B', '#34C759', '#2F8CFF', '#8E8E93'].map((c) => `<button style="background:${c}" data-tag="${c}" aria-label="태그"></button>`).join('')}</div>`;
    return `<button class="mi ${it.dis ? 'dis' : ''} ${it.sub ? 'has-sub' : ''}" data-k="${k}" ${it.dis ? 'aria-disabled="true"' : ''}><span class="chk">${it.check ? icon('check', 's') : ''}</span>${it.ws ? `<span class="wsdot" style="--ws:${it.ws}"></span>` : ''}<span class="lab">${esc(it.label)}</span>${it.sub ? icon('chevR', 's') : it.keys ? `<kbd>${esc(it.keys)}</kbd>` : ''}</button>`;
  }).join('');
}
function openMenu(items, x, y, opts = {}) {
  closeMenu();
  const el = document.createElement('div');
  el.className = 'menu' + (opts.cls ? ' ' + opts.cls : '');
  el.setAttribute('role', 'menu');
  el.innerHTML = menuHTML(items);
  $('#layer').append(el);
  placeFloating(el, x, y);
  OV.menu = { el, items, from: opts.from || null, onTag: opts.onTag };
  wireMenu(el, items, opts);
  return el;
}
function placeFloating(el, x, y, alignRight = false) {
  const r = el.getBoundingClientRect();
  let left = alignRight ? x - r.width : x;
  let top = y;
  if (left + r.width > innerWidth - 8) left = innerWidth - 8 - r.width;
  if (top + r.height > innerHeight - 8) top = Math.max(8, innerHeight - 8 - r.height);
  el.style.left = Math.max(8, left) + 'px';
  el.style.top = top + 'px';
}
function wireMenu(el, items, opts) {
  el.addEventListener('mouseover', (e) => {
    const b = e.target.closest('.mi');
    if (!b || b.parentElement !== el) return;
    const it = resolve(items[+b.dataset.k]);
    closeSub();
    if (it.sub && !it.dis) {
      const sub = document.createElement('div');
      sub.className = 'menu';
      sub.innerHTML = menuHTML(it.sub);
      $('#layer').append(sub);
      const r = b.getBoundingClientRect();
      placeFloating(sub, r.right + 2, r.top - 4);
      if (sub.getBoundingClientRect().left < r.right) placeFloating(sub, r.left - sub.offsetWidth - 2, r.top - 4);
      OV.sub = sub;
      b.classList.add('hot');
      wireMenu(sub, it.sub, opts);
    }
  });
  el.addEventListener('click', (e) => {
    const tagB = e.target.closest('[data-tag]');
    if (tagB) { OV.menu?.onTag?.(tagB.dataset.tag); closeMenu(); return; }
    const b = e.target.closest('.mi');
    if (!b) return;
    const it = resolve(items[+b.dataset.k]);
    if (it.dis || it.sub) return;
    closeMenu();
    it.run?.();
  });
}
function closeSub() {
  if (OV.sub) { OV.sub.remove(); OV.sub = null; }
  OV.menu?.el.querySelectorAll('.mi.hot').forEach((x) => x.classList.remove('hot'));
}
function closeMenu() {
  closeSub();
  $$('#win [aria-expanded="true"]').forEach((b) => b.setAttribute('aria-expanded', 'false'));
  if (OV.menu) { OV.menu.el.remove(); OV.menu = null; }
  $$('.mb-item.on').forEach((b) => b.classList.remove('on'));
}

function openBarMenu(key, btn) {
  const r = btn.getBoundingClientRect();
  openMenu(MENUS[key].items(), r.left, r.bottom + 4, { from: key });
  btn.classList.add('on');
}

function itemMenu(n) {
  const t = curTab();
  const ro = readOnly(nodeOf(t));
  const multi = t.sel.length > 1;
  const pinned = W().pinned.includes(n.path);
  return [
    { label: '열기', keys: '⌘O', run: () => openItem(n) },
    { label: '다음으로 열기', sub: [{ label: n.thumb ? '미리보기 (기본)' : '기본 앱', run: () => toast(`기본 앱으로 열어요: ${n.name}`) }, { label: '텍스트 편집기', run: () => toast('텍스트 편집기로 열어요') }, SEP, { label: '다른 앱…', dis: true }] },
    SEP,
    { label: '휴지통으로 이동', keys: '⌘⌫', run: trashSelected, dis: ro },
    SEP,
    M('getInfo'),
    { label: '이름 변경', keys: '↩', run: () => startRename(n.id), dis: ro || multi },
    { label: multi ? `${t.sel.length}개 항목 압축하기` : `‘${n.name}’ 압축하기`, run: compress, dis: ro },
    { label: '복제', keys: '⌘D', run: duplicate, dis: ro },
    SEP,
    { label: '훑어보기', keys: 'Space', run: quickLook, dis: multi },
    SEP,
    { label: '복사', keys: '⌘C', run: () => copySel(false) },
    M('copyPath'),
    SEP,
    { label: pinned ? '고정 풀기' : '이 공간에 고정', keys: '⌃⌘T', run: togglePin, dis: multi },
    SEP,
    { tags: true },
  ];
}
function folderMenu() {
  const t = curTab();
  const ro = readOnly(nodeOf(t));
  const n = nodeOf(t);
  const sortItem = (key, label) => ({ label, check: () => t.sort.key === key, run: () => { t.sort = { key, asc: t.sort.key === key ? !t.sort.asc : true }; render(); } });
  return [
    { label: '새 폴더', keys: '⇧⌘N', run: newFolder, dis: ro },
    { label: '붙여넣기', keys: '⌘V', run: () => paste(false), dis: ro || !S.clip },
    SEP,
    { label: '보기', sub: [M('viewIcon'), M('viewList'), M('viewCompact')] },
    { label: '정렬', sub: [sortItem('name', '이름'), sortItem('date', '수정한 날짜'), sortItem('size', '크기'), sortItem('kind', '종류')] },
    SEP,
    M('getInfo'),
    { label: n && W().pinned.includes(n.path) ? '고정 풀기' : '이 폴더를 이 공간에 고정', keys: '⌃⌘T', run: togglePin },
    { label: '터미널에서 열기', run: () => toast('터미널에서 이 폴더를 열어요') },
  ];
}
function wsMenuItems() {
  return [...S.ws.map((w, k) => ({ cmd: 'ws' + (k + 1), label: w.name, ws: w.color })), SEP, M('newWs'), { label: '작업 공간 설정…', run: () => openSettings('ws') }];
}

// 메뉴 막대 아이콘 (Windows 트레이 자리)
function openExtra() {
  const btn = $('#mbExtra');
  const r = btn.getBoundingClientRect();
  const el = openMenu([], r.right, r.bottom + 4, { cls: 'mextra', from: 'extra' });
  el.innerHTML = `<label class="search">${icon('search')}<input id="xq" placeholder="어디서든 이름으로 찾기" autocomplete="off" spellcheck="false" aria-label="이름으로 찾기"></label><div id="xres"></div><div class="msep"></div><button class="mi" data-x="open"><span class="chk"></span><span class="lab">사카두 창 보기</span><kbd>⌥Space</kbd></button><button class="mi" data-x="settings"><span class="chk"></span><span class="lab">설정…</span><kbd>⌘,</kbd></button><div class="msep"></div><button class="mi" data-x="quit"><span class="chk"></span><span class="lab">끝내기</span></button>`;
  placeFloating(el, r.right, r.bottom + 4, true);
  btn.classList.add('on');
  const q = $('#xq');
  const draw = () => {
    S.search.q = q.value;
    runSearch();
    $('#xres').innerHTML = S.search.hits.slice(0, 6).map((n, i) => `<button class="mi" data-hit="${i}"><span class="chk"></span>${fileIcon(n)}<span class="lab ell">${esc(n.name)}</span></button>`).join('');
  };
  q.addEventListener('input', draw);
  q.addEventListener('keydown', (e) => {
    if (e.isComposing) return;
    if (e.key === 'Enter' && S.search.hits[0]) { const n = S.search.hits[0]; closeMenu(); S.search.open = true; render(); openPath(n.path); }
    if (e.key === 'Escape') closeMenu();
  });
  el.addEventListener('click', (e) => {
    const h = e.target.closest('[data-hit]');
    if (h) { const n = S.search.hits[+h.dataset.hit]; closeMenu(); S.search.open = true; render(); openPath(n.path); return; }
    const x = e.target.closest('[data-x]');
    if (!x) return;
    closeMenu();
    if (x.dataset.x === 'settings') openSettings();
    if (x.dataset.x === 'quit') toast('시안이라 끝나지 않아요');
  });
  setTimeout(() => q.focus(), 0);
}

// ── 명령 메뉴 (⌘K) ─────────────────────────────────────
function palItems(q) {
  const pq = parseQuery(q);
  const hit = (s) => !pq || pq.groups.some((g) => g.every((t) => termAt(s, t) >= 0));
  const out = [];
  const tabs = [];
  panesShown().forEach((p, pi) => p.tabs.forEach((t, ti) => {
    const label = tabLabel(t);
    if (hit(label + ' ' + tabTitle(t))) tabs.push({ ic: 'layers', label, sub: tabTitle(t), keys: `${pi + 1}번 칸`, run: () => { W().active = pi; p.cur = ti; render(); } });
  }));
  const pins = W().pinned.map(node).filter(Boolean).filter((n) => hit(displayName(n) + ' ' + pathText(n))).map((n) => ({ ic: 'pin', label: displayName(n), sub: n.parent ? pathText(n.parent) : '', run: () => openPath(n.path) }));
  const rec = S.recent.map(node).filter(Boolean).filter((n) => hit(displayName(n) + ' ' + pathText(n))).map((n) => ({ ic: 'clock', label: displayName(n), sub: n.parent ? pathText(n.parent) : '', run: () => openPath(n.path) }));
  const wss = S.ws.map((w, k) => ({ ic: 'layers', label: `작업 공간: ${w.name}`, keys: `⌃${k + 1}`, run: () => switchWs(k) })).filter((x) => hit(x.label));
  const cmds = Object.entries(COMMANDS).filter(([, c]) => c.pal !== false).map(([id, c]) => ({ ic: CMD_IC[id] || 'more', label: cmdLabel(c), keys: c.keys, run: c.run, kw: c.kw || '' })).filter((x) => hit(x.label + ' ' + x.kw));
  const cap = q ? 8 : 4;
  if (tabs.length) out.push({ head: '열린 탭' }, ...tabs.slice(0, cap));
  if (pins.length) out.push({ head: '고정한 곳' }, ...pins.slice(0, cap));
  if (rec.length) out.push({ head: '최근 위치' }, ...rec.slice(0, cap));
  if (wss.length && q) out.push({ head: '작업 공간' }, ...wss);
  if (cmds.length) out.push({ head: '명령' }, ...cmds.slice(0, q ? 10 : 6));
  return out;
}
function openPalette() {
  closeMenu();
  closePalette();
  const layer = $('#layer');
  layer.insertAdjacentHTML('beforeend', `<div class="scrim" data-act="palClose"></div><div class="palette" role="dialog" aria-label="명령 메뉴"><div class="pal-in">${icon('search')}<input id="pq" placeholder="어디로 갈까요? 명령도 찾아요 (초성 OK)" autocomplete="off" spellcheck="false" aria-label="명령 메뉴 검색"><kbd>esc</kbd></div><div class="pal-list" id="plist"></div></div>`);
  OV.palette = { el: layer.lastElementChild, items: [], hot: 0 };
  const inp = $('#pq');
  const draw = () => {
    const items = palItems(inp.value);
    OV.palette.items = items;
    const firstRow = items.findIndex((x) => !x.head);
    if (OV.palette.hot < firstRow || items[OV.palette.hot]?.head || OV.palette.hot >= items.length) OV.palette.hot = firstRow;
    $('#plist').innerHTML = items.length
      ? items.map((x, k) => (x.head ? `<div class="pal-h">${esc(x.head)}</div>` : `<button class="pal-row ${k === OV.palette.hot ? 'hot' : ''}" data-k="${k}">${icon(x.ic)}<span class="lab ell">${esc(x.label)}</span><span class="sub ell">${esc(x.sub || '')}</span>${x.keys ? `<kbd>${esc(x.keys)}</kbd>` : ''}</button>`)).join('')
      : `<div class="pal-empty">‘${esc(inp.value)}’와 맞는 것이 없어요</div>`;
    $('#plist .pal-row.hot')?.scrollIntoView({ block: 'nearest' });
  };
  inp.addEventListener('input', () => { OV.palette.hot = -1; draw(); });
  inp.addEventListener('keydown', (e) => {
    if (e.isComposing) return;
    const items = OV.palette.items;
    const move = (d) => {
      let k = OV.palette.hot;
      do { k += d; } while (items[k] && items[k].head);
      if (items[k]) { OV.palette.hot = k; draw(); }
    };
    if (e.key === 'ArrowDown') { e.preventDefault(); move(1); }
    else if (e.key === 'ArrowUp') { e.preventDefault(); move(-1); }
    else if (e.key === 'Enter') { e.preventDefault(); const it = items[OV.palette.hot]; closePalette(); it?.run(); }
    else if (e.key === 'Escape') { e.preventDefault(); closePalette(); }
  });
  $('#plist').addEventListener('mousemove', (e) => {
    const r = e.target.closest('.pal-row');
    if (r && +r.dataset.k !== OV.palette.hot) { OV.palette.hot = +r.dataset.k; $$('#plist .pal-row').forEach((x) => x.classList.toggle('hot', x === r)); }
  });
  $('#plist').addEventListener('click', (e) => {
    const r = e.target.closest('.pal-row');
    if (!r) return;
    const it = OV.palette.items[+r.dataset.k];
    closePalette();
    it?.run();
  });
  draw();
  inp.focus();
}
function closePalette() {
  if (!OV.palette) return;
  OV.palette.el.previousElementSibling?.remove();
  OV.palette.el.remove();
  OV.palette = null;
  focusSink();
}

// ── 폴더로 이동 (⇧⌘G) ──────────────────────────────────
function openGoto() {
  closeGoto();
  const t = curTab();
  const cur = nodeOf(t);
  $('#layer').insertAdjacentHTML('beforeend', `<div class="scrim" data-act="gotoClose"></div><div class="goto" role="dialog" aria-label="폴더로 이동"><b>폴더로 이동</b><input id="gq" value="${esc(cur ? cur.path : '~/')}" spellcheck="false" autocomplete="off" aria-label="경로"><div class="hint">~ 는 홈 폴더예요. 예: ~/문서/회의록</div><div class="acts"><button class="btn" data-act="gotoClose">취소</button><button class="btn primary" data-act="gotoGo">이동</button></div></div>`);
  OV.goto = $('#layer').lastElementChild;
  const g = $('#gq');
  g.focus();
  g.select();
  g.addEventListener('keydown', (e) => {
    if (e.isComposing) return;
    if (e.key === 'Enter') { e.preventDefault(); gotoGo(); }
    if (e.key === 'Escape') { e.preventDefault(); closeGoto(); }
  });
}
function gotoGo() {
  const v = ($('#gq')?.value || '').trim().replace(/\/+$/, '') || '~';
  const n = node(v);
  if (!n) { toast(`그런 폴더가 없어요: ${v}`); return; }
  closeGoto();
  openPath(n.path);
}
function closeGoto() {
  if (!OV.goto) return;
  OV.goto.previousElementSibling?.remove();
  OV.goto.remove();
  OV.goto = null;
  focusSink();
}

// ── 설정 (⌘,) ──────────────────────────────────────────
const SET_TABS = [['general', '일반', 'gear'], ['ws', '작업 공간', 'layers'], ['search', '검색', 'search'], ['look', '모양', 'star'], ['keys', '단축키', 'list']];
const KEY_TABLE = [
  ['디스크 전체에서 찾기', 'Ctrl+F', '⌘F'], ['어디서든 찾기 (대기 중)', '트레이 단축키', '⌥Space'], ['명령 메뉴', 'Ctrl+K', '⌘K'],
  ['화면 나누기', 'Ctrl+1 ~ Ctrl+5', '⌥⌘1 ~ ⌥⌘5'], ['보기 방식', '칸 머리 단추', '⌘1 · ⌘2 · ⌘3'], ['다음 칸 / 이전 칸', 'Tab / Shift+Tab', 'Tab / ⇧Tab'],
  ['새 탭 / 탭 닫기', 'Ctrl+T / Ctrl+W', '⌘T / ⌘W'], ['다음 탭 / 이전 탭', '—', '⌃Tab / ⌃⇧Tab'], ['미리 보기 창', 'Alt+P', '⇧⌘P'], ['훑어보기', '—', 'Space'],
  ['이 공간에 고정', 'Ctrl+D', '⌃⌘T'], ['작업 공간 바꾸기', '레일', '⌃1 ~ ⌃9'], ['되돌리기', 'Ctrl+Z', '⌘Z'], ['휴지통으로', '탐색기와 같음', '⌘⌫'],
  ['이름 바꾸기', '탐색기와 같음', '↩'], ['열기', '탐색기와 같음', '⌘O · ⌘↓'], ['위 폴더', '탐색기와 같음', '⌘↑'], ['뒤로 / 앞으로', '탐색기와 같음', '⌘[ / ⌘]'],
  ['폴더로 이동', '주소 줄', '⇧⌘G · ⌘L'], ['복사 / 붙여넣기 / 옮기기', 'Ctrl+C / V / X', '⌘C / ⌘V / ⌥⌘V'], ['정보 가져오기', '—', '⌘I'], ['설정', '톱니', '⌘,'], ['사이드바 보기·숨기기', '—', '⌃⌘S'],
];
function openSettings(tab) {
  closeMenu();
  closeSettings();
  if (tab) S.setTab = tab;
  $('#layer').insertAdjacentHTML('beforeend', '<div class="scrim" data-act="setClose"></div><div class="set" role="dialog" aria-label="설정"></div>');
  OV.set = $('#layer').lastElementChild;
  drawSettings();
}
function drawSettings() {
  if (!OV.set) return;
  const tabs = SET_TABS.map(([k, l, ic]) => `<button class="set-tab ${S.setTab === k ? 'on' : ''}" data-act="setTab" data-v="${k}">${icon(ic)}<span>${l}</span></button>`).join('');
  OV.set.innerHTML = `<div class="set-bar"><div class="set-title"><div class="traffic" data-act="setClose" title="닫기 (⌘W)"><i></i><i></i><i></i></div><b>${esc(SET_TABS.find((x) => x[0] === S.setTab)[1])}</b></div><div class="set-tabs">${tabs}</div></div><div class="set-body">${setBody(S.setTab)}</div>`;
}
const sw = (on, key) => `<button class="switch" role="switch" aria-checked="${!!on}" data-act="setToggle" data-key="${key}"></button>`;
const grow = (title, desc, ctrl) => `<div class="grow"><div class="gl"><b>${title}</b>${desc ? `<span>${desc}</span>` : ''}</div>${ctrl || ''}</div>`;
const seg = (key, opts, cur, dis = []) => `<div class="seg">${opts.map(([v, l]) => `<button data-act="setSeg" data-key="${key}" data-v="${v}" aria-pressed="${v === cur}" ${dis.includes(v) ? 'disabled' : ''}>${l}</button>`).join('')}</div>`;
function setBody(tab) {
  if (tab === 'general') {
    return `<div class="set-h">대기</div><div class="box">${grow('메뉴 막대에서 대기', '창을 모두 닫아도 메뉴 막대에 남아요. ⌥Space로 어디서든 바로 찾아요.', sw(S.set.standby, 'standby'))}${grow('로그인할 때 열기', '', sw(S.set.login, 'login'))}</div>
      <div class="set-h">Finder와 함께 쓰기</div><div class="box">${grow('Finder 우클릭 메뉴에 ‘사카두에서 열기’', '맥은 기본 파일 관리자를 바꿀 수 없어요. 대신 Finder와 Dock의 폴더를 사카두로 바로 넘겨요.', sw(S.set.finderSvc, 'finderSvc'))}${grow('새 창이 처음 보여 줄 곳', '⌘N으로 창을 새로 열 때', seg('newWin', [['last', '마지막 작업 공간'], ['home', '홈']], S.set.newWin))}</div>`;
  }
  if (tab === 'ws') {
    const rows = S.ws.map((w, k) => `<div class="grow"><span class="ws-tile" style="--ws:${w.color}">${icon(w.glyph)}</span><div class="gl"><b>${esc(w.name)}</b><span>${LAYOUT_NAME[w.layout]} · 고정한 곳 ${w.pinned.length}개</span></div><span class="dim">⌃${k + 1}</span></div>`).join('');
    return `<div class="set-h">작업 공간</div><div class="box">${rows}</div>
      <div class="set-h">바꾸는 곳</div><div class="box">${grow('작업 공간을 바꾸는 곳', 'A안: 사이드바 맨 위 메뉴와 메뉴 막대 · B안: 왼쪽 레일', seg('dir', [['a', 'A안 사이드바 메뉴'], ['b', 'B안 레일']], S.dir))}${grow('레일 위치', 'B안에서 써요. 시안에서는 왼쪽만 그려요.', seg('rail', [['left', '왼쪽'], ['right', '오른쪽'], ['top', '위'], ['bottom', '아래']], 'left', ['right', 'top', 'bottom']))}</div>`;
  }
  if (tab === 'search') {
    return `<div class="set-h">찾을 곳</div><div class="box">${grow('홈 폴더', '늘 찾아요', icon('check'))}${grow('응용 프로그램', '늘 찾아요', icon('check'))}${grow('SAKADU USB', '꽂혀 있을 때만', sw(S.scope.usb, 'scope.usb'))}${grow('팀 NAS', '연결돼 있을 때만. 이름 목록은 메모리에만 둬요.', sw(S.scope.nas, 'scope.nas'))}</div>
      <div class="set-h">권한</div><div class="box">${grow('전체 디스크 접근', '다른 사용자 폴더나 시스템 폴더까지 찾을 때만 필요해요. 없어도 홈 폴더는 찾아요.', '<button class="btn" data-act="toastMsg" data-msg="시스템 설정의 개인정보 보호 및 보안을 열어요">시스템 설정 열기…</button>')}</div>
      <div class="set-h">색인</div><div class="box">${grow('이름만 메모리에 둬요', '파일 내용은 읽지 않고 디스크에 저장하지 않아요. 맥의 변경 기록(FSEvents)으로 늘 최신이에요.', '')}</div>`;
  }
  if (tab === 'look') {
    const sws = Object.entries(ACCENTS).map(([k, v]) => `<button data-act="setAccent" data-v="${k}" style="--sw:${v || '#0A72EF'}" aria-pressed="${S.accent === k}" aria-label="${k}"></button>`).join('');
    const rowKey = S.dir === 'a' ? (S.roomy ? '28' : '24') : S.dense ? '24' : '28';
    return `<div class="set-h">모양</div><div class="box">${grow('테마', '시스템을 고르면 macOS 모양 설정을 따라가요', seg('theme', [['system', '시스템'], ['light', '밝게'], ['dark', '어둡게']], S.themeMode))}${grow('강조 색', '선택, 켜진 단추, 포커스에만 써요', `<div class="swatches">${sws}</div>`)}${grow('목록 줄 높이', `지금 보는 ${S.dir === 'a' ? 'A안' : 'B안'}에 적용해요`, seg('rowh', [['24', '촘촘히 24'], ['28', '보통 28']], rowKey))}</div>`;
  }
  return `<div class="box"><table class="keys"><thead><tr><th>하는 일</th><th>Windows</th><th>맥</th></tr></thead><tbody>${KEY_TABLE.map((r) => `<tr><td>${esc(r[0])}</td><td>${esc(r[1])}</td><td>${esc(r[2])}</td></tr>`).join('')}</tbody></table></div>`;
}
function closeSettings() {
  if (!OV.set) return;
  OV.set.previousElementSibling?.remove();
  OV.set.remove();
  OV.set = null;
  focusSink();
}

// ── 끌어 놓기: 탭, 파일 ─────────────────────────────────
let drag = null;
document.addEventListener('dragstart', (e) => {
  const tabEl = e.target.closest?.('.tab');
  if (tabEl) {
    drag = { kind: 'tab', pane: +tabEl.dataset.pane, tab: +tabEl.dataset.tab };
    e.dataTransfer.effectAllowed = 'move';
    e.dataTransfer.setData('text/plain', tabEl.textContent);
    setTimeout(() => tabEl.classList.add('drag'), 0);
    return;
  }
  const it = e.target.closest?.('.it');
  if (it) {
    const i = +it.dataset.pane;
    const t = tabOf(paneAt(i));
    if (!t.sel.includes(it.dataset.id)) { t.sel = [it.dataset.id]; t.anchor = it.dataset.id; refreshSelection(i); }
    drag = { kind: 'items', pane: i, ids: t.sel.slice() };
    e.dataTransfer.effectAllowed = 'copyMove';
    e.dataTransfer.setData('text/plain', selItems(t).map((x) => x.name).join('\n'));
  }
});
function clearDropMarks() {
  $$('.drop-before').forEach((x) => x.classList.remove('drop-before'));
  $$('.drop-target').forEach((x) => x.classList.remove('drop-target'));
}
function tabDropIndex(strip, x) {
  const tabs = $$('.tab', strip);
  for (let k = 0; k < tabs.length; k++) {
    const r = tabs[k].getBoundingClientRect();
    if (x < r.left + r.width / 2) return k;
  }
  return tabs.length;
}
document.addEventListener('dragover', (e) => {
  if (!drag) return;
  clearDropMarks();
  if (drag.kind === 'tab') {
    const strip = e.target.closest('.tabs');
    const paneEl = e.target.closest('#win .pane');
    if (strip) {
      e.preventDefault();
      const k = tabDropIndex(strip, e.clientX);
      const tabs = $$('.tab', strip);
      (tabs[k] || $('.tab-add', strip)).classList.add('drop-before');
    } else if (paneEl && +paneEl.dataset.pane !== drag.pane) {
      e.preventDefault();
      paneEl.classList.add('drop-target');
    }
    return;
  }
  const folderEl = e.target.closest('.it');
  const bodyEl = e.target.closest('#win .pane-body');
  if (folderEl) {
    const n = FS.byId.get(folderEl.dataset.id);
    if (n && (n.type === 'folder') && !drag.ids.includes(n.id)) { e.preventDefault(); folderEl.classList.add('drop-target'); e.dataTransfer.dropEffect = e.altKey ? 'copy' : 'move'; return; }
  }
  if (bodyEl && +bodyEl.dataset.pane !== drag.pane) { e.preventDefault(); bodyEl.classList.add('drop-target'); e.dataTransfer.dropEffect = e.altKey ? 'copy' : 'move'; }
});
document.addEventListener('drop', (e) => {
  if (!drag) return;
  e.preventDefault();
  const d = drag;
  drag = null;
  clearDropMarks();
  if (d.kind === 'tab') {
    const src = paneAt(d.pane);
    const t = src.tabs[d.tab];
    const strip = e.target.closest('.tabs');
    const paneEl = e.target.closest('#win .pane');
    if (!strip && !paneEl) return;
    const destI = +(strip || paneEl).dataset.pane;
    if (!strip && destI === d.pane) return;
    const dest = paneAt(destI);
    let k = strip ? tabDropIndex(strip, e.clientX) : dest.tabs.length;
    src.tabs.splice(d.tab, 1);
    if (destI === d.pane && k > d.tab) k -= 1;
    dest.tabs.splice(k, 0, t);
    if (!src.tabs.length) src.tabs.push(mkTab(null));
    src.cur = Math.min(src.cur, src.tabs.length - 1);
    if (destI === d.pane) src.cur = k;
    else dest.cur = k;
    W().active = destI;
    render();
    return;
  }
  const items = d.ids.map((id) => FS.byId.get(id)).filter(Boolean);
  const folderEl = e.target.closest('.it');
  let dest = null;
  if (folderEl) { const n = FS.byId.get(folderEl.dataset.id); if (n && n.type === 'folder') dest = n; }
  if (!dest) { const bodyEl = e.target.closest('#win .pane-body'); if (bodyEl) dest = nodeOf(tabOf(paneAt(+bodyEl.dataset.pane))); }
  if (dest && items.length) moveNodes(items, dest, e.altKey);
});
document.addEventListener('dragend', () => { drag = null; clearDropMarks(); $$('.tab.drag').forEach((x) => x.classList.remove('drag')); });

// ── 입력: 누르기 ───────────────────────────────────────
let swallowClick = false;
document.addEventListener('mousedown', (e) => {
  if (OV.menu && !e.target.closest('.menu') && !e.target.closest('.mb-item')) {
    closeMenu();
    if (e.target.closest('#win, .stage')) swallowClick = true;
  }
  if (S.renaming && !e.target.closest('.rename')) {
    const r = $('#win .rename');
    if (r) commitRename(r);
  }
  const p = e.target.closest('#win .pane');
  if (p) {
    setActive(+p.dataset.pane);
    if (!e.target.closest('input')) setTimeout(focusSink, 0);
  }
});

const ACT = {
  back, fwd: forward, up,
  vpop: (el) => openVPop(el),
  view: (el) => { if (el.dataset.pane != null && +el.dataset.pane !== AP()) setActive(+el.dataset.pane); setView(el.dataset.v); },
  layoutMenu: (el) => { const r = el.getBoundingClientRect(); openMenu([M('layout1'), M('layout2h'), M('layout2v'), M('layout3'), M('layout4')], r.left, r.bottom + 6); el.setAttribute('aria-expanded', 'true'); },
  toggleInsp: () => runCmd('togglePreview'),
  toggleSidebar: () => runCmd('toggleSidebar'),
  searchClear: () => { S.search.q = ''; runSearch(); render(); $('#q')?.focus(); },
  searchClose: closeSearch,
  open: (el) => openPath(el.dataset.path),
  openHit: (el) => openHit(+el.dataset.i),
  crumb: (el) => { W().active = +el.dataset.pane; openPath(el.dataset.path, +el.dataset.pane); },
  tab: (el) => { const p = paneAt(+el.dataset.pane); W().active = +el.dataset.pane; p.cur = +el.dataset.tab; S.cardOff = null; render(); },
  closeTab: (el) => closeTab(+el.dataset.pane, +el.dataset.tab),
  newTab: (el) => newTab(+el.dataset.pane),
  sort: (el) => { const t = tabOf(paneAt(+el.dataset.pane)); const key = el.dataset.key; t.sort = { key, asc: t.sort.key === key ? !t.sort.asc : true }; render(); },
  viewMenu: (el) => {
    const i = +el.dataset.pane;
    W().active = i;
    const t = tabOf(paneAt(i));
    const size = (s, l) => ({ label: `아이콘 · ${l}`, check: () => t.view === 'icon' && t.iconSize === s, run: () => { t.view = 'icon'; t.iconSize = s; render(); } });
    const r = el.getBoundingClientRect();
    openMenu([size(128, '아주 크게'), size(96, '크게'), size(64, '보통'), SEP, M('viewList'), M('viewCompact')], r.right, r.bottom + 6);
    placeFloating(OV.menu.el, r.right, r.bottom + 6, true);
  },
  pinHere: (el) => { W().active = +el.dataset.pane; const t = curTab(); t.sel = []; togglePin(); },
  ws: (el) => switchWs(+el.dataset.i),
  wsAdd: addWs,
  wsMenu: (el) => { const r = el.getBoundingClientRect(); openMenu(wsMenuItems(), r.left, r.bottom + 4); },
  settings: () => openSettings(),
  secToggle: (el) => { S.collapsed[el.dataset.key] = !S.collapsed[el.dataset.key]; renderSidebar(); },
  favGroup: (el) => { const f = S.favs[+el.dataset.i]; f.open = !f.open; renderSidebar(); },
  eject: (el) => toast(`${node(el.dataset.path)?.name}을(를) 꺼낼 수 있어요 (시안이라 그대로 둬요)`),
  reconnect: (el) => {
    const n = node(el.dataset.path);
    toast(`${n.name}에 연결하는 중…`, { ms: 1400 });
    setTimeout(() => { n.offline = false; render(); toast(`${n.name}에 다시 연결했어요`); }, 1200);
  },
  cardClose: () => { S.cardOff = curTab().sel[0]; placeCard(); },
  quickLook,
  qlClose: closeQL,
  qlOpen: () => { const n = FS.byId.get(curTab().sel[0]); closeQL(); if (n) openItem(n); },
  inspOpen: () => { const n = selItems(curTab())[0]; if (n) openItem(n); },
  inspPin: () => { const n = selItems(curTab())[0]; if (!n) return; S.refs = S.refs.includes(n.id) ? S.refs.filter((x) => x !== n.id) : [...S.refs, n.id]; renderInsp(); },
  ref: (el) => { const n = FS.byId.get(el.dataset.id); if (n) openPath(n.path); },
  undo,
  palClose: closePalette,
  gotoClose: closeGoto,
  gotoGo,
  setClose: closeSettings,
  setTab: (el) => { S.setTab = el.dataset.v; drawSettings(); },
  setToggle: (el) => {
    const k = el.dataset.key;
    if (k.startsWith('scope.')) { const s = k.slice(6); S.scope[s] = !S.scope[s]; if (S.search.open) { runSearch(); renderSidebar(); } }
    else S.set[k] = !S.set[k];
    drawSettings();
  },
  setSeg: (el) => {
    const k = el.dataset.key, v = el.dataset.v;
    if (k === 'theme') {
      const theme = v === 'system' ? (matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light') : v;
      setTheme(theme, v);
    } else if (k === 'dir') { setDir(v); }
    else if (k === 'rowh') { if (S.dir === 'a') S.roomy = v === '28'; else S.dense = v === '24'; render(); }
    else if (k === 'newWin') S.set.newWin = v;
    drawSettings();
  },
  setAccent: (el) => { S.accent = el.dataset.v; applyTokens(S.theme); applyAccent(); render(); drawSettings(); },
  toastMsg: (el) => toast(el.dataset.msg),
  dir: (el) => setDir(el.dataset.v),
  theme: (el) => setTheme(el.dataset.v, el.dataset.v),
  spec: (el) => toggleSpec(el.dataset.v),
  specTab: (el) => { S.specTab = el.dataset.v; renderSpec(); },
  specClose: () => { S.spec = false; S.inspect = false; hideInspect(); fit(); syncReview(); },
  inspectToggle: () => { S.inspect = !S.inspect; if (!S.inspect) hideInspect(); renderSpec(); },
  feat: (el) => { const f = FEATURES[+el.dataset.i]; f.demo?.(); },
  extra: () => (OV.menu?.from === 'extra' ? closeMenu() : openExtra()),
};

document.addEventListener('click', (e) => {
  if (swallowClick) { swallowClick = false; return; }
  const mb = e.target.closest('.mb-item[data-menu]');
  if (mb) {
    if (OV.menu?.from === mb.dataset.menu) closeMenu();
    else openBarMenu(mb.dataset.menu, mb);
    return;
  }
  const it = e.target.closest('#win .it');
  if (it && !e.target.closest('.rename')) return onItemClick(it, e);
  const a = e.target.closest('[data-act]');
  if (a) {
    const fn = ACT[a.dataset.act];
    if (fn) { e.preventDefault(); fn(a, e); }
    return;
  }
  const body = e.target.closest('#win .pane-body');
  if (body && !e.target.closest('.start, .banner')) {
    const t = tabOf(paneAt(+body.dataset.pane));
    if (t.sel.length) { t.sel = []; refreshSelection(+body.dataset.pane); }
  }
});
function onItemClick(el, e) {
  const i = +el.dataset.pane;
  const t = tabOf(paneAt(i));
  const id = el.dataset.id;
  if (e.detail >= 2) {
    const n = FS.byId.get(id);
    if (n) openItem(n, i);
    return;
  }
  const items = itemsOf(t);
  if (e.metaKey) {
    t.sel = t.sel.includes(id) ? t.sel.filter((x) => x !== id) : [...t.sel, id];
    t.anchor = id;
  } else if (e.shiftKey && t.anchor) {
    const a = items.findIndex((x) => x.id === t.anchor), b = items.findIndex((x) => x.id === id);
    t.sel = items.slice(Math.min(a, b), Math.max(a, b) + 1).map((x) => x.id);
  } else {
    if (t.sel.length !== 1 || t.sel[0] !== id) S.cardOff = null;
    t.sel = [id];
    t.anchor = id;
  }
  refreshSelection(i);
  if (OV.ql) fillQL();
}

document.addEventListener('contextmenu', (e) => {
  const inWin = e.target.closest('#win');
  if (!inWin) return;
  e.preventDefault();
  const it = e.target.closest('.it');
  const p = e.target.closest('.pane');
  if (p) setActive(+p.dataset.pane);
  if (it) {
    const t = tabOf(paneAt(+it.dataset.pane));
    if (!t.sel.includes(it.dataset.id)) { t.sel = [it.dataset.id]; t.anchor = it.dataset.id; refreshSelection(+it.dataset.pane); }
    const n = FS.byId.get(it.dataset.id);
    openMenu(itemMenu(n), e.clientX, e.clientY, { onTag: (c) => { for (const x of selItems(t)) x.tag = x.tag === c ? null : c; render(); } });
  } else if (e.target.closest('.pane-body') && !curTab().start) {
    openMenu(folderMenu(), e.clientX, e.clientY);
  }
});

document.addEventListener('mouseover', (e) => {
  if (!OV.menu?.from || OV.menu.from === 'extra') return;
  const mb = e.target.closest('.mb-item[data-menu]');
  if (mb && mb.dataset.menu !== OV.menu.from) openBarMenu(mb.dataset.menu, mb);
});

// ── 입력: 글자 ─────────────────────────────────────────
document.addEventListener('input', (e) => {
  const el = e.target;
  if (el.id === 'q') {
    S.search.q = el.value;
    S.search.open = true;
    runSearch();
    const sb = $('#sbbody');
    if (sb) sb.innerHTML = resultsPanel();
    el.closest('.search').classList.toggle('open', true);
    return;
  }
  if (el.classList.contains('filter')) {
    const i = +el.dataset.pane;
    const t = tabOf(paneAt(i));
    t.filter = el.value;
    el.closest('.filter-wrap').classList.toggle('on', !!el.value);
    const body = $(`#win .pane-body[data-pane="${i}"]`);
    if (body) body.innerHTML = bodyHTML(t, i);
    const visible = new Set(itemsOf(t).map((x) => x.id));
    t.sel = t.sel.filter((id) => visible.has(id));
    refreshSelection(i);
    return;
  }
  if (el.classList.contains('vpop-range')) { applyStop(+el.dataset.pane, +el.value); return; }
  if (el.classList.contains('viewslide')) {
    const i = +el.dataset.pane;
    const t = tabOf(paneAt(i));
    const k = +el.value;
    const view = k === 0 ? 'compact' : k === 1 ? 'list' : 'icon';
    if (k >= 2) t.iconSize = 48 + (k - 2) * 16;
    el.setAttribute('aria-valuetext', vStopName(k));
    const wrap = el.closest('.vslide');
    wrap.title = `보기: ${vStopName(k)} (⌘1·⌘2·⌘3)`;
    wrap.querySelector('.vs-name').textContent = vStopName(k);
    const body = $(`#win .pane-body[data-pane="${i}"]`);
    if (view !== t.view) {
      t.view = view;
      if (body) body.innerHTML = bodyHTML(t, i);
      renderToolbar();
      placeCard();
    } else {
      const grid = body?.querySelector('.icons');
      if (grid) { grid.style.setProperty('--thumb', t.iconSize + 'px'); grid.style.setProperty('--tile-w', t.iconSize + 32 + 'px'); }
    }
    return;
  }
  if (el.classList.contains('iconsize')) {
    const t = tabOf(paneAt(+el.dataset.pane));
    t.iconSize = +el.value;
    const grid = $(`#win .pane-body[data-pane="${el.dataset.pane}"] .icons`);
    if (grid) { grid.style.setProperty('--thumb', t.iconSize + 'px'); grid.style.setProperty('--tile-w', t.iconSize + 32 + 'px'); }
  }
});
document.addEventListener('compositionstart', (e) => {
  if (e.target.classList?.contains('filter')) e.target.closest('.filter-wrap').classList.add('on');
});
document.addEventListener('focusin', (e) => {
  if (e.target.id === 'q' && !S.search.open) {
    S.search.open = true;
    renderSidebar();
    e.target.closest('.search').classList.add('open');
  }
});
document.addEventListener('focusout', (e) => {
  if (e.target.classList?.contains('rename') && S.renaming) setTimeout(() => { if (S.renaming) commitRename(e.target); }, 0);
});

// ── 입력: 키 ───────────────────────────────────────────
const KEYNAME = { ArrowUp: '↑', ArrowDown: '↓', ArrowLeft: '←', ArrowRight: '→', Backspace: '⌫', Enter: '↩', Escape: 'Esc', Space: 'Space', Tab: 'Tab', BracketLeft: '[', BracketRight: ']', Comma: ',', Period: '.', Slash: '/', Equal: '+', Minus: '−' };
function keyId(e) {
  let k = '';
  if (e.ctrlKey) k += '⌃';
  if (e.altKey) k += '⌥';
  if (e.shiftKey) k += '⇧';
  if (e.metaKey) k += '⌘';
  const c = e.code || '';
  let key;
  if (c.startsWith('Digit')) key = c.slice(5);
  else if (c.startsWith('Key')) key = c.slice(3);
  else key = KEYNAME[c] || KEYNAME[e.key] || e.key;
  return k + key;
}
const TEXT_OK = new Set(['⌘K', '⌘F', '⌘T', '⌘,', '⇧⌘P', '⌃⌘S', '⌥⌘1', '⌥⌘2', '⌥⌘3', '⌥⌘4', '⌥⌘5', '⌥Space', '⇧⌘G']);

function moveSel(dir, extend) {
  const i = AP();
  const t = curTab();
  const items = itemsOf(t);
  if (!items.length || t.start) return;
  const paneEl = $(`#win .pane[data-pane="${i}"]`);
  let step = 1;
  if (t.view === 'icon' && (dir === '↑' || dir === '↓')) {
    const tiles = $$('.tile', paneEl);
    step = Math.max(1, tiles.filter((x) => x.offsetTop === tiles[0].offsetTop).length);
  }
  if (t.view === 'compact' && (dir === '←' || dir === '→')) {
    const rows = $$('.crow', paneEl);
    step = Math.max(1, rows.filter((x) => x.offsetLeft === rows[0].offsetLeft).length);
  }
  if (t.view === 'list' && (dir === '←' || dir === '→')) return;
  const last = t.sel.length ? items.findIndex((x) => x.id === t.sel[t.sel.length - 1]) : -1;
  const delta = dir === '↑' || dir === '←' ? -step : step;
  const next = last < 0 ? (delta > 0 ? 0 : items.length - 1) : Math.max(0, Math.min(items.length - 1, last + delta));
  const id = items[next].id;
  if (extend && t.anchor) {
    const a = items.findIndex((x) => x.id === t.anchor);
    t.sel = items.slice(Math.min(a, next), Math.max(a, next) + 1).map((x) => x.id);
    if (next < a) t.sel.reverse();
  } else {
    t.sel = [id];
    t.anchor = id;
    S.cardOff = null;
  }
  refreshSelection(i);
  $(`#win .pane[data-pane="${i}"] .it[data-id="${id}"]`)?.scrollIntoView({ block: 'nearest' });
  if (OV.ql) fillQL();
}

document.addEventListener('keydown', (e) => {
  const id = keyId(e);
  const target = e.target;
  const isSink = target.classList?.contains('filter');
  const isText = !isSink && target.matches?.('input, textarea');

  if (OV.ql) {
    if (id === 'Space' || id === 'Esc' || id === '⌘W') { e.preventDefault(); closeQL(); focusSink(); return; }
    if (['↑', '↓', '←', '→'].includes(id)) { e.preventDefault(); moveSel(id, false); return; }
    return;
  }
  if (OV.menu) {
    if (id === 'Esc') { e.preventDefault(); closeMenu(); focusSink(); }
    if (OV.menu?.from === 'extra') return;
    return;
  }
  if (OV.palette || OV.goto) return;
  if (OV.set) {
    if (id === 'Esc' || id === '⌘W') { e.preventDefault(); closeSettings(); }
    return;
  }
  if (e.isComposing || e.keyCode === 229) return;

  if (target.classList?.contains('rename')) {
    if (id === '↩') { e.preventDefault(); commitRename(target); }
    if (id === 'Esc') { e.preventDefault(); cancelRename(); }
    return;
  }
  if (target.id === 'q') {
    const s = S.search;
    if (id === '↓' || id === '↑') {
      e.preventDefault();
      if (!s.hits.length) return;
      s.hot = Math.max(0, Math.min(s.hits.length - 1, s.hot + (id === '↓' ? 1 : -1)));
      $$('#reslist .res').forEach((r, k) => r.classList.toggle('hot', k === s.hot));
      $('#reslist .res.hot')?.scrollIntoView({ block: 'nearest' });
      return;
    }
    if (id === '↩') { e.preventDefault(); openHit(s.hot, true); return; }
    if (id === 'Esc') { e.preventDefault(); if (s.q) { s.q = ''; target.value = ''; runSearch(); renderSidebar(); } else closeSearch(); return; }
  }
  if (id === '⌥Space') { e.preventDefault(); openExtra(); return; }
  if (isText) {
    if (TEXT_OK.has(id) && KEYMAP[id]) { e.preventDefault(); runCmd(KEYMAP[id]); }
    return;
  }

  if (isSink && target.value) {
    if (id === 'Esc') { e.preventDefault(); target.value = ''; target.dispatchEvent(new Event('input', { bubbles: true })); return; }
    if (id === '↩') {
      e.preventDefault();
      const t = curTab();
      const first = itemsOf(t)[0];
      if (first) openItem(first);
      return;
    }
    if (id === 'Space' || id === '⌫' || id === '⇧Space') return;
    if (!e.metaKey && !e.ctrlKey && e.key.length === 1) return;
  }

  if (['↑', '↓', '←', '→', '⇧↑', '⇧↓', '⇧←', '⇧→'].includes(id)) { e.preventDefault(); moveSel(id.replace('⇧', ''), id.startsWith('⇧')); return; }
  if (id === 'Space') { e.preventDefault(); quickLook(); return; }
  if (id === '↩') { e.preventDefault(); if (curTab().sel.length === 1) startRename(); return; }
  if (id === 'Esc') {
    e.preventDefault();
    if (S.search.open) return closeSearch();
    const t = curTab();
    if (t.sel.length) { t.sel = []; refreshSelection(); }
    return;
  }
  const ctrlDigit = id.match(/^⌃([1-9])$/);
  if (ctrlDigit) { e.preventDefault(); switchWs(+ctrlDigit[1] - 1); return; }
  const cmd = KEYMAP[id];
  if (cmd) { e.preventDefault(); runCmd(cmd); return; }
  if (!isSink && !e.metaKey && !e.ctrlKey && !e.altKey && e.key.length === 1) {
    const f = $('#win .pane.on .filter');
    if (f) f.focus({ preventScroll: true });
  }
});

// ── 이름표: 아이콘만 있는 단추에 올리면 이름과 단축키 ─────────
// 맥 기본 말풍선 대신, 단추 바로 아래 작은 검은 이름표. 한 번 뜬 뒤에는 옆 단추로 옮겨도 바로 뜬다.
const TIP = { el: null, timer: 0, warm: 0, target: null };
function showTip(b, raw) {
  const m = raw.match(/^(.*?)\s*\(([^()]*)\)\s*$/);
  const name = m ? m[1] : raw;
  const keys = m ? m[2] : '';
  if (!TIP.el) { TIP.el = document.createElement('div'); TIP.el.className = 'tip'; TIP.el.setAttribute('role', 'tooltip'); document.body.append(TIP.el); }
  const el = TIP.el;
  el.innerHTML = `<span>${esc(name)}</span>${keys ? `<kbd>${esc(keys)}</kbd>` : ''}`;
  el.hidden = false;
  const r = b.getBoundingClientRect();
  const w = el.offsetWidth, h = el.offsetHeight;
  let top = r.bottom + 6;
  if (top + h > innerHeight - 8) top = r.top - h - 6;
  el.style.left = Math.max(8, Math.min(innerWidth - 8 - w, r.left + r.width / 2 - w / 2)) + 'px';
  el.style.top = top + 'px';
}
function hideTip() {
  clearTimeout(TIP.timer);
  if (TIP.el && !TIP.el.hidden) { TIP.el.hidden = true; TIP.warm = performance.now(); }
  TIP.target = null;
}
document.addEventListener('mouseover', (e) => {
  const b = e.target.closest?.('#win button, #layer button');
  if (b && b === TIP.target) return;
  hideTip();
  if (!b || b.closest('.menu') || b.textContent.trim()) return;
  if (b.hasAttribute('title')) { b.dataset.tip = b.getAttribute('title'); b.removeAttribute('title'); }
  const raw = b.dataset.tip || b.getAttribute('aria-label');
  if (!raw) return;
  TIP.target = b;
  TIP.timer = setTimeout(() => { if (TIP.target === b && b.isConnected) showTip(b, raw); }, performance.now() - TIP.warm < 800 ? 0 : 450);
});
document.addEventListener('mousedown', hideTip, true);
document.addEventListener('scroll', hideTip, true);
document.addEventListener('mouseleave', hideTip);

// ── 시안 도구: A/B, 테마, 규격 패널, 기능 지도, 가리키기 ─────
// 정한 조합: A 뼈대 + 이어진 탭 + 누르면 뜨는 보기 조절바 (2026-12-08 결정)
const PICKED = { dir: 'a', tabStyle: 'folder', viewAt: 'pop' };
const isPicked = () => S.dir === PICKED.dir && tabStyle() === PICKED.tabStyle && viewAt() === PICKED.viewAt;
function setDir(v) {
  if (v === 'pick') {
    Object.assign(S, PICKED);
    localStorage.setItem('sk.tabs', PICKED.tabStyle);
    localStorage.setItem('sk.viewat', PICKED.viewAt);
  } else {
    S.dir = v;
    // A안·B안은 처음 모습 그대로 비교
    S.tabStyle = '';
    S.viewAt = '';
    localStorage.setItem('sk.tabs', '');
    localStorage.setItem('sk.viewat', '');
  }
  localStorage.setItem('sk.dir', S.dir);
  render();
}
function syncReview() {
  $$('.review [data-act="dir"]').forEach((b) => b.setAttribute('aria-pressed', b.dataset.v === 'pick' ? isPicked() : !isPicked() && b.dataset.v === S.dir));
  $$('.review [data-act="theme"]').forEach((b) => b.setAttribute('aria-pressed', b.dataset.v === S.theme));
  $$('.review [data-act="spec"]').forEach((b) => b.setAttribute('aria-pressed', S.spec && S.specTab === b.dataset.v));
  const ts = $('#rvTabs'), va = $('#rvView');
  if (ts) ts.value = tabStyle();
  if (va) va.value = viewAt();
}
function toggleSpec(tab) {
  if (S.spec && S.specTab === tab) { S.spec = false; S.inspect = false; hideInspect(); }
  else { S.spec = true; S.specTab = tab; }
  fit();
  renderSpec();
  syncReview();
}

const FEATURES = [
  { name: '바로 찾기', win: 'Ctrl+F, 왼쪽 결과 패널', mac: '<em>⌘F</em> 도구 막대 검색 칸. 결과는 사이드바 자리에 남아요', demo: () => { openSearch(); const q = $('#q'); q.value = '제주'; q.dispatchEvent(new Event('input', { bubbles: true })); } },
  { name: '대기 중 찾기', win: '트레이 + 단축키', mac: '<em>메뉴 막대 아이콘</em>, 창을 닫아도 <em>⌥Space</em>', demo: () => openExtra() },
  { name: '화면 나누기', win: 'Ctrl+1~5', mac: '<em>⌥⌘1~5</em>, 보기 메뉴 › 화면 나누기', demo: () => runCmd('layout4') },
  { name: '칸마다 탭, 탭 끌어 옮기기', win: 'Ctrl+T·W, 끌기', mac: '<em>⌘T·⌘W</em>, <em>⌃Tab</em>, 탭을 끌어 순서·칸 옮기기', demo: () => runCmd('newTab') },
  { name: '칸마다 보기 방식', win: '칸 머리 단추', mac: 'A: 도구 막대가 지금 칸에 적용, <em>⌘1~3</em> · B: 칸 머리 단추', demo: () => runCmd('viewIcon') },
  { name: '명령 메뉴', win: 'Ctrl+K, 초성', mac: '<em>⌘K</em>, 초성 그대로 (ㅎㅁ → 화면)', demo: () => openPalette() },
  { name: '우클릭 메뉴, 되돌리기', win: '탐색기 메뉴, Ctrl+Z', mac: '맥 메뉴(<em>정보 가져오기, 태그</em>), <em>⌘⌫</em> 휴지통, <em>⌘Z</em>', demo: () => demoPhoto(() => { const el = $('#win .pane.on .it.sel'); if (el) { const r = el.getBoundingClientRect(); el.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, clientX: r.left + 20, clientY: r.top + 20 })); } }) },
  { name: '미리 보기 카드', win: '옆 칸 오른쪽 아래', mac: '같아요. 사진·글·문서 첫 장', demo: () => demoPhoto() },
  { name: '훑어보기', win: '—', mac: '<em>Space</em> (맥 기본 습관)', demo: () => demoPhoto(quickLook) },
  { name: '미리 보기 창, 참고 파일 고정', win: 'Alt+P', mac: '<em>⇧⌘P</em> 오른쪽 패널', demo: () => demoPhoto(() => { S.insp = true; render(); }) },
  { name: '압축 파일 안 보기', win: 'zip·7z·tar', mac: '같아요. 경로에 <em>읽기 전용</em> 표시', demo: () => openPath('~/다운로드/sakadu-0.13.0-mac.zip') },
  { name: '작업 공간', win: '레일, 위치 바꾸기', mac: 'A: 사이드바 맨 위 메뉴 + 메뉴 막대 <em>작업 공간</em> · B: 레일 · <em>⌃1~9</em>', demo: () => switchWs((S.wsi + 1) % S.ws.length) },
  { name: '고정한 곳, 즐겨찾기 그룹', win: 'Ctrl+D', mac: '<em>⌃⌘T</em> (Finder ‘사이드바에 추가’와 같은 키)', demo: () => runCmd('pin') },
  { name: '새 탭 시작 화면', win: '고정한 곳 + 최근 위치', mac: '같아요. 디스크 남은 공간도', demo: () => runCmd('newTab') },
  { name: '드라이브 사용량', win: '드라이브 줄 막대', mac: '사이드바 <em>위치</em>에 막대, 외장 디스크 꺼내기', demo: null },
  { name: 'NAS 연결 끊김', win: '마지막으로 본 목록', mac: '같아요. <em>다시 연결</em> 단추', demo: () => openPath('smb://팀 NAS') },
  { name: '글자 입력으로 걸러 보기', win: '그냥 치기, Esc', mac: '같아요. 한글 조합도 그 자리에서', demo: null },
  { name: '경로 입력', win: '주소 줄', mac: '<em>⇧⌘G</em> 폴더로 이동, <em>⌘L</em>', demo: () => openGoto() },
  { name: '끌어 놓기, 복사·옮기기', win: '탐색기와 같음', mac: '끌면 옮기기(<em>⌥</em> 누르면 복사), <em>⌘C</em> → <em>⌥⌘V</em> 옮기기', demo: null },
  { name: '설정', win: '왼쪽 아래 톱니', mac: '<em>⌘,</em> 설정 창 (B안은 톱니도)', demo: () => openSettings('general') },
  { name: '기본 파일 관리자', win: '설정에서 켜기', mac: '맥은 Finder를 바꿀 수 없어요. 대신 Finder 우클릭 <em>사카두에서 열기</em>', demo: () => openSettings('general') },
  { name: '다크 모드, 동작 줄이기', win: 'Windows 설정을 따라감', mac: 'macOS 모양과 <em>동작 줄이기</em>를 따라가요', demo: () => runCmd('theme') },
];
function demoPhoto(then) {
  switchWs(0);
  const w = W();
  w.active = 0;
  const p = w.panes[0];
  let k = p.tabs.findIndex((t) => t.path === '~/사진/제주살이');
  if (k < 0) { p.tabs.unshift(mkTab('~/사진/제주살이', 'icon')); k = 0; }
  p.cur = k;
  const t = p.tabs[k];
  const n = node('~/사진/제주살이/성산 일출.jpg');
  t.sel = n ? [n.id] : [];
  t.anchor = t.sel[0];
  S.cardOff = null;
  render();
  if (then) setTimeout(then, 60);
}

function renderSpec() {
  const el = $('#spec');
  el.hidden = !S.spec;
  if (!S.spec) return;
  const c = TOKENS.color[S.theme];
  const segH = `<div class="seg"><button data-act="specTab" data-v="spec" aria-pressed="${S.specTab === 'spec'}">규격</button><button data-act="specTab" data-v="map" aria-pressed="${S.specTab === 'map'}">기능 지도</button></div>`;
  let body = '';
  if (S.specTab === 'spec') {
    const fmtT = (t) => `${t.size}/${t.line} · ${t.weight} · ${t.track > 0 ? '+' : t.track < 0 ? '−' : ''}${Math.abs(t.track)}`;
    const resolveC = (k) => (k.startsWith('#') ? k : getComputedStyle(document.documentElement).getPropertyValue('--c-' + k.replace(/[A-Z]/g, (m) => '-' + m.toLowerCase())).trim() || c[k]);
    body = `<div class="tok" style="box-shadow:none;padding-top:0">${grow('가리켜서 값 보기', '창 안의 무엇이든 가리키면 글자·크기·여백·색과 그 값의 이름이 떠요', sw(S.inspect, 'x').replace('data-act="setToggle" data-key="x"', 'data-act="inspectToggle"'))}</div>
      <h4>글자</h4><p class="note">${esc(TOKENS.font.note)}</p>
      ${TOKENS.type.map((t) => `<div class="tok"><span class="tok-name">${t.name}</span><span class="tok-val">${fmtT(t)}</span><div class="tok-spec" style="font:var(--t-${t.css});letter-spacing:var(--t-${t.css}-track)">${t.mono ? '견적_2026.md  1,280 B' : '제주살이 정리 · 성산 일출.jpg 175 KB'}</div><div class="tok-use">${esc(t.use)}</div></div>`).join('')}
      <h4>간격 · 4pt 단위 (막대는 4배)</h4>${TOKENS.space.map((s) => `<div class="tok"><span class="tok-name">${s.name}</span><span class="tok-val">${s.v}</span><div class="tok-spec"><div class="tok-bar" style="width:${s.v * 4}px"></div></div><div class="tok-use">${esc(s.use)}</div></div>`).join('')}
      <h4>크기</h4>${TOKENS.size.map((s) => `<div class="tok"><span class="tok-name">${s.name}</span><span class="tok-val">${s.v}</span><div class="tok-use">${esc(s.use)}</div></div>`).join('')}
      <h4>둥글기</h4>${TOKENS.radius.map((s) => `<div class="tok"><span class="tok-name">${s.name}</span><span class="tok-val">${s.v}</span><div class="tok-spec"><div class="tok-rad" style="border-radius:${s.v}px"></div></div><div class="tok-use">${esc(s.use)}</div></div>`).join('')}
      <h4>글자 색과 대비 · ${S.theme === 'dark' ? '어둡게' : '밝게'}</h4>${TOKENS.contrast.map((k) => {
        const fg = resolveC(k.fg), bg = resolveC(k.bg);
        const r = Contrast.ratio(fg, bg);
        const ok = r >= k.min;
        return `<div class="tok"><span class="tok-sw"><i style="background:${bg};box-shadow:inset 0 0 0 0.5px var(--c-sep-strong)"><b style="display:grid;place-items:center;height:100%;font:var(--t-strong);color:${fg}">가</b></i><span class="tok-name">${k.fg.startsWith('#') ? '흰 글자' : k.fg} / ${k.bg}</span></span><span class="tok-val">${r.toFixed(1)}:1 <span class="badge ${ok ? 'ok' : 'no'}">${ok ? '통과' : '모자람'} ${k.min}:1</span></span><div class="tok-use">${esc(k.use)} · ${Contrast.hex(fg)} on ${Contrast.hex(bg)}</div></div>`;
      }).join('')}
      <h4>맥에 맞춰 바꾼 값</h4>${TOKENS.mac.map((m) => `<div class="mac-note"><b>${esc(m.what)}</b><span>${esc(m.why)}</span></div>`).join('')}
      <h4>정한 조합 · 12월 8일</h4>${[
        ['뼈대', 'A안 (Finder 구조)'],
        ['작업 공간', '사이드바 맨 위 메뉴'],
        ['경로', '칸 아래 경로 막대'],
        ['선택', '진한 파랑 + 흰 글자'],
        ['칸', '가는 선으로 나눔'],
        ['단추', '아이콘만. 올리면 둥근 바탕 + 이름표, 켜져 있으면 바탕 유지'],
        ['파일 줄', '24'],
        ['탭', '이어진 탭 (고른 탭이 아래 내용과 붙음)'],
        ['보기 방식', '칸 아래 단추 → 누르면 조절바 (간단히 → 목록 → 아이콘 작게 → 크게)'],
      ].map(([a, b]) => `<div class="mac-note"><b>${a}</b><span>${b}</span></div>`).join('')}
      <h4>A안과 B안의 차이</h4>${[
        ['작업 공간', 'A: 사이드바 맨 위 메뉴 · B: 왼쪽 레일'],
        ['경로', 'A: 칸 아래 경로 막대 (Finder 자리) · B: 칸 위 경로 줄'],
        ['보기 방식', 'A: 도구 막대 (지금 칸) · B: 칸마다 단추'],
        ['선택', 'A: 진한 파랑 + 흰 글자 · B: 옅은 파랑'],
        ['칸', 'A: 가는 선으로 나눔 · B: 떠 있는 카드'],
        ['단추', 'A: 알약 36 · B: 단추판 32'],
        ['파일 줄', 'A: 24 · B: 28'],
      ].map(([a, b]) => `<div class="mac-note"><b>${a}</b><span>${b}</span></div>`).join('')}`;
  } else {
    body = `<p class="note">Windows 0.13.0의 기능을 맥에서 어떻게 쓰는지예요. ‘보기’를 누르면 시안에서 바로 보여 줘요.</p>${FEATURES.map((f, i) => `<div class="feat"><b>${esc(f.name)}</b><div class="map">Windows: ${esc(f.win)}<br>맥: ${f.mac}</div>${f.demo ? `<button class="btn" data-act="feat" data-i="${i}">보기</button>` : ''}</div>`).join('')}`;
  }
  el.innerHTML = `<div class="spec-head">${segH}<button class="icon-btn" data-act="specClose" aria-label="규격 패널 닫기">${icon('x')}</button></div><div class="spec-body">${body}</div>`;
}

// 가리키기: 계산된 값을 단계 이름으로 되돌려 보여 준다
const insBox = () => $('.ins-box');
const insTip = () => $('.ins-tip');
function hideInspect() {
  insBox().hidden = true;
  insTip().hidden = true;
}
function tokenFor(list, v) {
  const t = list.find((x) => x.v === v);
  return t ? t.name : null;
}
function colorName(rgb) {
  if (!rgb || rgb === 'rgba(0, 0, 0, 0)' || rgb === 'transparent') return null;
  const hex = Contrast.hex(rgb);
  const p = Contrast.parse(rgb);
  const theme = TOKENS.color[S.theme];
  const root = getComputedStyle(document.documentElement);
  for (const k of Object.keys(theme)) {
    const v = root.getPropertyValue('--c-' + k.replace(/[A-Z]/g, (m) => '-' + m.toLowerCase())).trim();
    if (!v) continue;
    const q = Contrast.parse(v);
    if (Math.abs(q[0] - p[0]) < 1.5 && Math.abs(q[1] - p[1]) < 1.5 && Math.abs(q[2] - p[2]) < 1.5 && Math.abs((q[3] ?? 1) - (p[3] ?? 1)) < 0.02) return `${hex}${p[3] < 1 ? ' ' + Math.round(p[3] * 100) + '%' : ''} → ${k}`;
  }
  if (p[0] === 255 && p[1] === 255 && p[2] === 255) return `#FFFFFF${p[3] < 1 ? ' ' + Math.round(p[3] * 100) + '%' : ''}`;
  return `${hex}${p[3] < 1 ? ' ' + Math.round(p[3] * 100) + '%' : ''}`;
}
function describe(el) {
  const cs = getComputedStyle(el);
  const lines = [];
  const cls = [...el.classList].filter((c) => !['on', 'cur', 'sel', 'hot', 'it'].includes(c)).slice(0, 2).join('.');
  lines.push(`<b>${el.tagName.toLowerCase()}${cls ? '.' + cls : ''}</b>`);
  lines.push(`크기    ${el.offsetWidth} × ${el.offsetHeight}${tokenFor(TOKENS.size, el.offsetHeight) ? '  (높이 ' + tokenFor(TOKENS.size, el.offsetHeight) + ')' : ''}`);
  const hasText = [...el.childNodes].some((n) => n.nodeType === 3 && n.textContent.trim());
  if (hasText || el.matches('input, b, span, kbd, h2, h3, h4, p')) {
    const size = parseFloat(cs.fontSize), line = parseFloat(cs.lineHeight) || Math.round(size * 1.2), weight = +cs.fontWeight;
    const track = cs.letterSpacing === 'normal' ? 0 : parseFloat(cs.letterSpacing);
    const t = TOKENS.type.find((x) => x.size === size && x.line === line && x.weight === weight);
    lines.push(`글자    ${size}/${line} · ${weight} · 자간 ${track}${t ? '  → ' + t.name : ''}`);
    lines.push(`글자 색  ${colorName(cs.color)}`);
  }
  const bg = colorName(cs.backgroundColor);
  if (bg) lines.push(`바탕    ${bg}`);
  const pads = [cs.paddingTop, cs.paddingRight, cs.paddingBottom, cs.paddingLeft].map((v) => parseFloat(v));
  if (pads.some((v) => v)) lines.push(`안쪽    ${pads.map((v) => tokenFor(TOKENS.space, v) || v).join(' ')}`);
  const gap = parseFloat(cs.columnGap) || parseFloat(cs.rowGap);
  if (gap && (cs.display.includes('flex') || cs.display.includes('grid'))) lines.push(`사이    ${tokenFor(TOKENS.space, gap) || gap}`);
  const rad = parseFloat(cs.borderTopLeftRadius);
  if (rad) lines.push(`둥글기   ${rad >= 999 ? '알약' : tokenFor(TOKENS.radius, rad) || rad}`);
  return lines.join('\n');
}
document.addEventListener('mousemove', (e) => {
  if (!S.inspect) return;
  const el = e.target.closest('#win *');
  if (!el || el.closest('svg') && el.tagName.toLowerCase() !== 'svg') {
    if (!el) return hideInspect();
  }
  const target = el.closest('svg') || el;
  const r = target.getBoundingClientRect();
  const box = insBox();
  box.hidden = false;
  Object.assign(box.style, { left: r.left + 'px', top: r.top + 'px', width: r.width + 'px', height: r.height + 'px' });
  const tip = insTip();
  tip.hidden = false;
  tip.innerHTML = describe(target);
  const tr = tip.getBoundingClientRect();
  let x = e.clientX + 16, y = e.clientY + 16;
  if (x + tr.width > innerWidth - 8) x = e.clientX - tr.width - 16;
  if (y + tr.height > innerHeight - 8) y = e.clientY - tr.height - 16;
  Object.assign(tip.style, { left: x + 'px', top: y + 'px' });
});
document.addEventListener('mouseleave', hideInspect);

// ── 창 크기 맞추기 ─────────────────────────────────────
function fit() {
  const stage = $('.stage');
  const specW = S.spec ? 360 + SPL : 0;
  const availW = stage.clientWidth - 48 - specW;
  const availH = stage.clientHeight - 8;
  const w = Math.min(1440, Math.max(1120, availW));
  const h = Math.min(880, Math.max(720, availH));
  const sc = Math.min(1, availW / w, availH / h);
  const win = $('#win');
  win.style.width = w + 'px';
  win.style.height = h + 'px';
  win.style.transform = sc < 1 ? `scale(${sc})` : '';
  const sizer = $('#sizer');
  sizer.style.width = w * sc + 'px';
  sizer.style.height = h * sc + 'px';
  $('#spec').style.height = h * sc + 'px';
  S.scale = sc;
  placeCard();
}

function clock() {
  const d = new Date();
  const days = '일월화수목금토';
  const h = d.getHours();
  $('#clock').textContent = `${d.getMonth() + 1}월 ${d.getDate()}일 (${days[d.getDay()]}) ${h < 12 ? '오전' : '오후'} ${h % 12 || 12}:${String(d.getMinutes()).padStart(2, '0')}`;
}

// ── 시작 ───────────────────────────────────────────────
// 주소 뒤에 ?dir=b&theme=dark&demo=search 처럼 붙이면 그 상태로 연다 (검토·화면 찍기용)
const PARAMS = new URLSearchParams(location.search);
if (PARAMS.get('dir') === 'a' || PARAMS.get('dir') === 'b') { S.dir = PARAMS.get('dir'); S.tabStyle = ''; S.viewAt = ''; }
if (PARAMS.get('dir') === 'pick') Object.assign(S, PICKED);
if (TAB_STYLES.some(([k]) => k === PARAMS.get('tabs'))) S.tabStyle = PARAMS.get('tabs');
if (VIEW_AT.some(([k]) => k === PARAMS.get('viewat'))) S.viewAt = PARAMS.get('viewat');
if (PARAMS.get('theme') === 'light' || PARAMS.get('theme') === 'dark') { S.theme = PARAMS.get('theme'); S.themeMode = S.theme; }
const DEMOS = {
  vpop: () => { const b = $('#win .vbtn[data-pane="' + (+PARAMS.get('pane') || 0) + '"]'); if (b) openVPop(b); },
  photo: () => demoPhoto(),
  search: () => FEATURES[0].demo(),
  palette: () => { openPalette(); const p = $('#pq'); p.value = 'ㅎㅁ'; p.dispatchEvent(new Event('input', { bubbles: true })); },
  menu: () => openBarMenu('view', $('.mb-item[data-menu="view"]')),
  context: () => FEATURES[6].demo(),
  ql: () => demoPhoto(quickLook),
  insp: () => FEATURES[9].demo(),
  settings: () => openSettings(PARAMS.get('tab') || 'general'),
  spec: () => toggleSpec('spec'),
  map: () => toggleSpec('map'),
  start: () => runCmd('newTab'),
  zip: () => openPath('~/다운로드/sakadu-0.13.0-mac.zip'),
  nas: () => openPath('smb://팀 NAS'),
  ws2: () => switchWs(1),
  ws3: () => switchWs(2),
  extra: () => openExtra(),
  layout4: () => runCmd('layout4'),
};

document.documentElement.dataset.theme = S.theme;
applyTokens(S.theme);
$('#mbExtra').innerHTML = icon('mark');
clock();
setInterval(clock, 30000);
addEventListener('resize', fit);
matchMedia('(prefers-color-scheme: dark)').addEventListener('change', (e) => { if (S.themeMode === 'system') setTheme(e.matches ? 'dark' : 'light'); });
// 시안 도구 막대: 탭 모양·보기 단추 자리 고르기
for (const [id, list] of [['rvTabs', TAB_STYLES], ['rvView', VIEW_AT]]) {
  const el = document.getElementById(id);
  el.innerHTML = list.map(([k, l]) => `<option value="${k}">${l}</option>`).join('');
  el.addEventListener('change', () => {
    if (id === 'rvTabs') { S.tabStyle = el.value; localStorage.setItem('sk.tabs', el.value); }
    else { S.viewAt = el.value; localStorage.setItem('sk.viewat', el.value); }
    render();
  });
}
fit();
render();
if (DEMOS[PARAMS.get('demo')]) setTimeout(() => DEMOS[PARAMS.get('demo')](), 50);
