// 시안용 아이콘. 실제 앱은 SF Symbols(도구 막대·사이드바)와 맥이 주는 파일 아이콘(NSWorkspace)을 쓴다.
'use strict';

const ICON_PATHS = {
  chevL: '<path d="M10 3.5 5.5 8l4.5 4.5"/>',
  chevR: '<path d="M6 3.5 10.5 8 6 12.5"/>',
  chevU: '<path d="M3.5 10 8 5.5l4.5 4.5"/>',
  chevD: '<path d="M3.5 6 8 10.5 12.5 6"/>',
  search: '<circle cx="7" cy="7" r="4.5"/><path d="m10.4 10.4 3.4 3.4"/>',
  grid: '<rect x="2.5" y="2.5" width="4.5" height="4.5" rx="1.2"/><rect x="9" y="2.5" width="4.5" height="4.5" rx="1.2"/><rect x="2.5" y="9" width="4.5" height="4.5" rx="1.2"/><rect x="9" y="9" width="4.5" height="4.5" rx="1.2"/>',
  list: '<path d="M5.5 4h8M5.5 8h8M5.5 12h8"/><circle cx="2.8" cy="4" r=".6" fill="currentColor"/><circle cx="2.8" cy="8" r=".6" fill="currentColor"/><circle cx="2.8" cy="12" r=".6" fill="currentColor"/>',
  compact: '<path d="M2.5 4h4.5M2.5 8h4.5M2.5 12h4.5M9.5 4h4M9.5 8h4M9.5 12h4"/>',
  layout: '<rect x="1.75" y="2.75" width="12.5" height="10.5" rx="2"/><path d="M8 2.75v10.5"/>',
  l1: '<rect x="1.75" y="2.75" width="12.5" height="10.5" rx="2"/>',
  l2h: '<rect x="1.75" y="2.75" width="12.5" height="10.5" rx="2"/><path d="M8 2.75v10.5"/>',
  l2v: '<rect x="1.75" y="2.75" width="12.5" height="10.5" rx="2"/><path d="M1.75 8h12.5"/>',
  l3: '<rect x="1.75" y="2.75" width="12.5" height="10.5" rx="2"/><path d="M5.9 2.75v10.5M10.1 2.75v10.5"/>',
  l4: '<rect x="1.75" y="2.75" width="12.5" height="10.5" rx="2"/><path d="M8 2.75v10.5M1.75 8h12.5"/>',
  inspector: '<rect x="1.75" y="2.75" width="12.5" height="10.5" rx="2"/><path d="M10 2.75v10.5"/>',
  sidebar: '<rect x="1.75" y="2.75" width="12.5" height="10.5" rx="2"/><path d="M6 2.75v10.5"/>',
  plus: '<path d="M8 3.5v9M3.5 8h9"/>',
  x: '<path d="m4.5 4.5 7 7M11.5 4.5l-7 7"/>',
  gear: '<circle cx="8" cy="8" r="2.1"/><path d="M8 1.8v1.7M8 12.5v1.7M1.8 8h1.7M12.5 8h1.7M3.6 3.6l1.2 1.2M11.2 11.2l1.2 1.2M3.6 12.4l1.2-1.2M11.2 4.8l1.2-1.2"/>',
  pin: '<path d="M4.5 2.5h7v11l-3.5-2.6-3.5 2.6z"/>',
  clock: '<circle cx="8" cy="8" r="5.75"/><path d="M8 4.8v3.4l2.2 1.4"/>',
  house: '<path d="M2.5 7.4 8 2.9l5.5 4.5V13a.5.5 0 0 1-.5.5h-3v-4H6v4H3a.5.5 0 0 1-.5-.5z"/>',
  desktop: '<rect x="2" y="3" width="12" height="8" rx="1.5"/><path d="M6 13.5h4M8 11v2.5"/>',
  download: '<circle cx="8" cy="8" r="5.75"/><path d="M8 4.8v6M5.6 8.6 8 11l2.4-2.4"/>',
  doc: '<path d="M4.5 2.5h4.8l2.7 2.7v8.3H4.5z"/><path d="M9.3 2.5v2.7H12"/>',
  folder: '<path d="M2 4.5a1 1 0 0 1 1-1h3l1.5 1.5H13a1 1 0 0 1 1 1V12a1 1 0 0 1-1 1H3a1 1 0 0 1-1-1z"/>',
  photo: '<rect x="2" y="3" width="12" height="10" rx="1.5"/><circle cx="5.6" cy="6.4" r="1.1"/><path d="m2.4 11.6 3.4-3.2 2.9 2.7 2-1.8 2.9 2.6"/>',
  briefcase: '<rect x="2" y="5" width="12" height="8.5" rx="1.5"/><path d="M6 5V3.5h4V5M2 8.6h12"/>',
  code: '<path d="M5.5 4.5 2 8l3.5 3.5M10.5 4.5 14 8l-3.5 3.5"/>',
  hdd: '<rect x="1.75" y="4.5" width="12.5" height="7" rx="1.6"/><path d="M4.2 8h4"/><circle cx="11.4" cy="8" r=".7" fill="currentColor"/>',
  nas: '<rect x="2" y="2.5" width="12" height="5" rx="1.2"/><rect x="2" y="8.5" width="12" height="5" rx="1.2"/><circle cx="4.6" cy="5" r=".6" fill="currentColor"/><circle cx="4.6" cy="11" r=".6" fill="currentColor"/>',
  usb: '<rect x="1.75" y="4.5" width="12.5" height="7" rx="1.6"/><path d="M4.2 8h4"/><circle cx="11.4" cy="8" r=".7" fill="currentColor"/>',
  eject: '<path d="M8 3.6 12.4 9H3.6z"/><path d="M3.6 12.2h8.8"/>',
  trash: '<path d="M3 4.5h10M6.5 4.5V3h3v1.5M4.5 4.5l.6 8.5a1 1 0 0 0 1 .9h3.8a1 1 0 0 0 1-.9l.6-8.5"/>',
  undo: '<path d="M5.5 3.5 2.5 6.5l3 3"/><path d="M2.5 6.5h7a3.8 3.8 0 0 1 0 7.6H7"/>',
  expand: '<path d="M9.5 2.5h4v4M6.5 13.5h-4v-4M13.5 2.5 9 7M2.5 13.5 7 9"/>',
  lock: '<rect x="3.5" y="7" width="9" height="6.5" rx="1.5"/><path d="M5.5 7V5.5a2.5 2.5 0 0 1 5 0V7"/>',
  check: '<path d="m3.5 8.5 3 3 6-7"/>',
  more: '<circle cx="3.5" cy="8" r=".9" fill="currentColor"/><circle cx="8" cy="8" r=".9" fill="currentColor"/><circle cx="12.5" cy="8" r=".9" fill="currentColor"/>',
  offline: '<circle cx="8" cy="8" r="5.75"/><path d="m4 4 8 8"/>',
  refresh: '<path d="M13 4.5V7.5h-3"/><path d="M12.6 7.5A5 5 0 1 0 13 10"/>',
  apps: '<rect x="2.5" y="2.5" width="4.5" height="4.5" rx="1.4"/><rect x="9" y="2.5" width="4.5" height="4.5" rx="1.4"/><rect x="2.5" y="9" width="4.5" height="4.5" rx="1.4"/><rect x="9" y="9" width="4.5" height="4.5" rx="1.4"/>',
  sizeS: '<rect x="5" y="5" width="6" height="6" rx="1.2"/>',
  sizeL: '<rect x="2.5" y="2.5" width="11" height="11" rx="2"/>',
  filter: '<path d="M2.5 3.5h11l-4.3 5v4l-2.4 1v-5z"/>',
  layers: '<path d="m8 2.5 5.5 3L8 8.5l-5.5-3z"/><path d="m2.5 8.2 5.5 3 5.5-3M2.5 10.9l5.5 3 5.5-3"/>',
  mark: '<circle cx="4.2" cy="9.6" r="2.1"/><circle cx="12" cy="6.2" r="2.1" fill="currentColor"/><path d="M6 8.3c1.6-1.4 2.8-2 4.3-2.1"/>',
  star: '<path d="m8 2.6 1.6 3.4 3.7.4-2.8 2.5.8 3.7L8 10.7l-3.3 1.9.8-3.7-2.8-2.5 3.7-.4z"/>',
};

function icon(name, cls = '') {
  return `<svg class="ic ${cls}" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${ICON_PATHS[name] || ''}</svg>`;
}

// 파일 아이콘 (색 있는 그림). 크기는 CSS가 정한다.
const DOC_COLORS = {
  pdf: '#E0443E', docx: '#2B67D1', xlsx: '#1E8E4E', pptx: '#D9632B', hwp: '#1F8FA8', key: '#2C7BE5', md: '#5F636B', txt: '#7A7F87',
  csv: '#1E8E4E', rs: '#B5552B', toml: '#7A5C3E', psd: '#2B7FD8', heic: '#7A7F87', png: '#7A7F87', jpg: '#7A7F87', '': '#7A7F87',
};

function folderSVG(tint = '#4FA3E8') {
  return `<svg class="fi" viewBox="0 0 32 32" aria-hidden="true"><path d="M3 8.8A2.3 2.3 0 0 1 5.3 6.5h6.3c.7 0 1.3.3 1.8.8l1.3 1.4c.4.4 1 .7 1.6.7h10.4A2.3 2.3 0 0 1 29 11.7v12.5a2.3 2.3 0 0 1-2.3 2.3H5.3A2.3 2.3 0 0 1 3 24.2z" fill="${tint}"/><path d="M3 13.2a2 2 0 0 1 2-2h22a2 2 0 0 1 2 2v11a2.3 2.3 0 0 1-2.3 2.3H5.3A2.3 2.3 0 0 1 3 24.2z" fill="#79BDF2"/><path d="M3 13.2a2 2 0 0 1 2-2h22a2 2 0 0 1 2 2" fill="none" stroke="#fff" stroke-opacity=".5"/></svg>`;
}

function docSVG(ext) {
  const c = DOC_COLORS[ext] || DOC_COLORS[''];
  const label = (ext || 'doc').toUpperCase().slice(0, 4);
  return `<svg class="fi" viewBox="0 0 32 32" aria-hidden="true"><path d="M8 3.5h10.8L25 9.7V27a1.5 1.5 0 0 1-1.5 1.5h-15A1.5 1.5 0 0 1 7 27V5A1.5 1.5 0 0 1 8.5 3.5z" fill="#fff" stroke="rgba(0,0,0,.2)"/><path d="M18.8 3.5v4.7a1.5 1.5 0 0 0 1.5 1.5H25" fill="#EEF0F3" stroke="rgba(0,0,0,.2)"/><rect x="9.5" y="18.5" width="13" height="6.5" rx="1.6" fill="${c}"/><text x="16" y="23.4" font-size="4.8" font-weight="700" text-anchor="middle" fill="#fff" font-family="-apple-system, sans-serif">${label}</text></svg>`;
}

function zipSVG() {
  return `<svg class="fi" viewBox="0 0 32 32" aria-hidden="true"><path d="M8 3.5h10.8L25 9.7V27a1.5 1.5 0 0 1-1.5 1.5h-15A1.5 1.5 0 0 1 7 27V5A1.5 1.5 0 0 1 8.5 3.5z" fill="#F2F3F5" stroke="rgba(0,0,0,.2)"/><path d="M15 3.5v2h2v2h-2v2h2v2h-2v2h2v2" stroke="#8A8E96" stroke-width="1.2" fill="none"/><rect x="13.6" y="16" width="4.8" height="6" rx="1.2" fill="#8A8E96"/></svg>`;
}

function appSVG() {
  return `<svg class="fi" viewBox="0 0 32 32" aria-hidden="true"><rect x="4" y="4" width="24" height="24" rx="6.5" fill="#2F6FEB"/><circle cx="12.4" cy="18.6" r="3.2" fill="none" stroke="#fff" stroke-width="1.6"/><circle cx="20.4" cy="13" r="3.2" fill="#fff"/><path d="M15 16.6c1.6-1.6 2.8-2.4 3.8-2.8" stroke="#fff" stroke-width="1.6" fill="none" stroke-linecap="round"/></svg>`;
}

function driveSVG(n) {
  if (n.type === 'nas') return `<svg class="fi" viewBox="0 0 32 32" aria-hidden="true"><rect x="5" y="5" width="22" height="10" rx="2.5" fill="#8C939D"/><rect x="5" y="17" width="22" height="10" rx="2.5" fill="#A3AAB3"/><circle cx="9.5" cy="10" r="1.2" fill="#fff"/><circle cx="9.5" cy="22" r="1.2" fill="#fff"/></svg>`;
  const body = n.external ? '#E9A23B' : '#A9B0B9';
  return `<svg class="fi" viewBox="0 0 32 32" aria-hidden="true"><rect x="3" y="9" width="26" height="14" rx="3.5" fill="${body}"/><rect x="3" y="9" width="26" height="7" rx="3.5" fill="#fff" fill-opacity=".25"/><circle cx="24" cy="18.5" r="1.3" fill="#fff"/></svg>`;
}

function fileIcon(n) {
  if (n.type === 'folder') return folderSVG();
  if (n.type === 'zip') return zipSVG();
  if (n.type === 'app') return appSVG();
  if (n.type === 'drive' || n.type === 'nas') return driveSVG(n);
  return docSVG(n.ext);
}

// 문서 첫 장 흉내 (PDF·문서·표·발표 자료). 실제 앱은 Quick Look 썸네일을 쓴다.
function pageSVG(n) {
  const c = DOC_COLORS[n.ext] || '#5F636B';
  const title = n.name.replace(/\.[^.]+$/, '');
  let body = '';
  if (n.ext === 'xlsx' || n.ext === 'csv') {
    for (let r = 0; r < 9; r++) for (let k = 0; k < 4; k++) body += `<rect x="${22 + k * 30}" y="${46 + r * 10}" width="28" height="8" fill="${r === 0 ? c : '#EEF0F3'}" opacity="${r === 0 ? 0.85 : 1}"/>`;
  } else if (n.ext === 'pptx' || n.ext === 'key') {
    body = `<rect x="22" y="44" width="116" height="60" rx="3" fill="${c}" opacity=".12"/><rect x="34" y="56" width="60" height="7" rx="2" fill="${c}"/><rect x="34" y="70" width="80" height="4" rx="2" fill="#C9CED6"/><rect x="34" y="80" width="70" height="4" rx="2" fill="#C9CED6"/>`;
  } else {
    for (let i = 0; i < 8; i++) body += `<rect x="22" y="${48 + i * 8}" width="${i % 3 === 2 ? 70 : 116}" height="3.4" rx="1.7" fill="#D3D7DE"/>`;
  }
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 160 120"><rect width="160" height="120" fill="#EEF0F3"/><rect x="12" y="8" width="136" height="112" fill="#fff"/><rect x="22" y="20" width="56" height="7" rx="2" fill="#1B1C1F"/><text x="22" y="38" font-size="7" fill="#5F636B" font-family="-apple-system, sans-serif">${title.replace(/[<&]/g, '')}</text>${body}</svg>`;
  return 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(svg);
}
