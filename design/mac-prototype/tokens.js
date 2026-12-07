// 사카두 맥 시안의 디자인 값. 화면(CSS 변수), 규격 패널, 가리키기 기능이 모두 이 한 곳을 읽는다.
// 기준: docs/design-rules.md (4pt 격자, 글자 4단계, 굵기 400·600). 맥에 맞춰 바꾼 값은 `mac`에 까닭을 적는다.
'use strict';

const TOKENS = {
  font: {
    ui: '-apple-system, BlinkMacSystemFont, "Apple SD Gothic Neo", "Helvetica Neue", sans-serif',
    mono: 'ui-monospace, "SF Mono", Menlo, monospace',
    note: '시스템 글꼴: 영문·숫자는 SF Pro, 한글은 Apple SD Gothic Neo. 앱에 글꼴 파일을 넣지 않는다.',
  },

  // 글자 단계. size/line은 pt, track은 pt(자간, 0이면 SF 자동 자간 그대로)
  type: [
    { name: 'T_TITLE', css: 'title', size: 15, line: 20, weight: 600, track: -0.2, use: '창 제목, 작업 공간 이름, 판 제목' },
    { name: 'T_BODY', css: 'body', size: 13, line: 18, weight: 400, track: 0, use: '파일 이름, 사이드바, 메뉴, 경로' },
    { name: 'T_BODY_STRONG', css: 'strong', size: 13, line: 18, weight: 600, track: 0, use: '지금 탭, 미리 보기 파일 이름' },
    { name: 'T_SMALL', css: 'small', size: 12, line: 16, weight: 400, track: 0, use: '날짜·크기 열, 아래쪽 경로, 설명' },
    { name: 'T_LABEL', css: 'label', size: 11, line: 14, weight: 600, track: 0.1, use: '사이드바 구역 이름, 개수' },
    { name: 'T_MONO', css: 'mono', size: 12, line: 18, weight: 400, track: 0, mono: true, use: '글 파일 미리 보기' },
  ],

  space: [
    { name: 'SP_HAIR', v: 2, use: '붙어 있는 것 사이' },
    { name: 'SP_XS', v: 4, use: '한 덩어리 안' },
    { name: 'SP_S', v: 8, use: '아이콘과 글자, 칸 사이' },
    { name: 'SP_M', v: 12, use: '줄 안쪽 여백' },
    { name: 'SP_L', v: 16, use: '칸·카드 안쪽, 묶음 사이' },
    { name: 'SP_XL', v: 24, use: '큰 묶음 사이' },
    { name: 'SP_XXL', v: 32, use: '화면 구역 사이' },
  ],

  size: [
    { name: 'ROW_H', css: 'row', v: 28, use: '사이드바 줄, B안 파일 줄' },
    { name: 'ROW_H_MAC', css: 'row-mac', v: 24, use: 'A안 파일 줄 (Finder 밀도)' },
    { name: 'MENU_ROW', css: 'menu-row', v: 24, use: '메뉴 줄 (실제 앱은 맥 시스템 메뉴)' },
    { name: 'CTRL_H', css: 'ctrl', v: 32, use: '단추, 입력 칸, 탭' },
    { name: 'TOOL_H', css: 'tool', v: 36, use: '도구 막대 단추 묶음' },
    { name: 'HEAD_H', css: 'head', v: 44, use: 'B안 칸 머리, 검색 결과 줄' },
    { name: 'BAR_H', css: 'bar', v: 52, use: '도구 막대' },
    { name: 'ICON', css: 'icon', v: 16, use: '기본 아이콘' },
    { name: 'ICON_S', css: 'icon-s', v: 12, use: '화살표, 경로 아이콘' },
  ],

  radius: [
    { name: 'R_WIN', css: 'win', v: 18, use: '창 (실제 앱은 맥이 정함)' },
    { name: 'R_CARD', css: 'card', v: 14, use: '칸, 카드, 떠 있는 판' },
    { name: 'R_CTRL', css: 'ctrl', v: 10, use: '단추, 입력 칸, 탭' },
    { name: 'R_ROW', css: 'row', v: 6, use: '줄 강조' },
  ],

  // 색. 글자는 세 단계(text·dim·faint)만. 대비 목표는 pane 바탕 기준.
  color: {
    light: {
      window: '#F1F2F4', pane: '#FFFFFF', paneSunk: '#FAFAFB', strip: '#F4F5F7', field: '#EEF0F3',
      text: '#1B1C1F', dim: '#5F636B', faint: '#8A8E96',
      sep: 'rgba(0,0,0,0.08)', sepStrong: 'rgba(0,0,0,0.14)',
      hover: 'rgba(27,28,31,0.06)', press: 'rgba(27,28,31,0.10)',
      accent: '#0A72EF', selFill: '#0064E1', accentSoft: '#DCE8FD', chip: '#0B57C8', selInactive: '#E2E4E8',
      glass: 'rgba(247,248,250,0.62)', glassStrong: 'rgba(250,251,252,0.78)', glassStroke: 'rgba(255,255,255,0.65)',
      under: 'rgba(232,236,241,0.40)', capsule: 'rgba(255,255,255,0.78)', capsuleStroke: 'rgba(0,0,0,0.10)',
      media: '#F3F4F6',
    },
    dark: {
      window: '#141518', pane: '#1E1F23', paneSunk: '#1A1B1E', strip: '#18191C', field: '#2A2C31',
      text: '#ECEDEF', dim: '#A3A6AD', faint: '#7E828A',
      sep: 'rgba(255,255,255,0.08)', sepStrong: 'rgba(255,255,255,0.14)',
      hover: 'rgba(255,255,255,0.06)', press: 'rgba(255,255,255,0.10)',
      accent: '#4C9BFF', selFill: '#0B5FD6', accentSoft: '#1F3354', chip: '#9CC3FF', selInactive: '#34373E',
      glass: 'rgba(38,39,44,0.58)', glassStrong: 'rgba(34,35,40,0.80)', glassStroke: 'rgba(255,255,255,0.10)',
      under: 'rgba(20,22,26,0.40)', capsule: 'rgba(58,60,66,0.72)', capsuleStroke: 'rgba(255,255,255,0.10)',
      media: '#26282D',
    },
  },

  contrast: [
    { fg: 'text', bg: 'pane', min: 7, use: '이름, 제목' },
    { fg: 'dim', bg: 'pane', min: 4.5, use: '날짜·크기, 설명' },
    { fg: 'faint', bg: 'pane', min: 3, use: '개수, 꺼진 것 (작은 글자에 쓰지 않음)' },
    { fg: '#FFFFFF', bg: 'selFill', min: 4.5, use: 'A안 선택 줄 위 흰 글자' },
    { fg: 'text', bg: 'accentSoft', min: 7, use: 'B안 선택 줄 위 글자' },
  ],

  // design-rules.md와 다르게 둔 값과 까닭
  mac: [
    { what: 'T_LABEL 굵기 400 → 600, 색 faint → dim', why: '맥 사이드바 구역 이름은 굵은 11pt가 시스템 모양이고, 11pt에 faint는 대비가 모자라요.' },
    { what: 'A안 파일 줄 28 → 24 (ROW_H_MAC)', why: 'Finder 목록 밀도에 맞춰요. B안은 사카두 28 그대로. 설정 → 모양에서 바꿔 비교해요.' },
    { what: '도구 막대 단추 32 → 36 (TOOL_H)', why: '최신 macOS 도구 막대의 둥근 단추 묶음 높이에 맞춰요.' },
    { what: '파일 크기 1024 → 1000 단위', why: 'Finder가 1 KB = 1000 B로 보여 줘요. 같은 파일이 두 앱에서 다른 크기로 보이지 않게 해요.' },
    { what: 'A안 선택: 옅은 파랑 → 진한 파랑 + 흰 글자', why: '맥 목록의 선택 모양이에요. 다른 칸으로 옮기면 회색으로 바뀌어 지금 칸을 알려 줘요.' },
    { what: '메뉴 줄 28 → 24 (MENU_ROW)', why: '우클릭·메뉴 막대 메뉴는 맥 시스템 메뉴를 그대로 써요. 시안은 그 크기를 흉내 내요.' },
  ],
};

// 대비 계산 (WCAG 상대 휘도). rgba는 바탕 위에 겹친 색으로 바꿔 계산한다.
const Contrast = (() => {
  function parse(c) {
    c = c.trim();
    if (c.startsWith('#')) {
      const h = c.length === 4 ? c.slice(1).split('').map((x) => x + x).join('') : c.slice(1);
      return [parseInt(h.slice(0, 2), 16), parseInt(h.slice(2, 4), 16), parseInt(h.slice(4, 6), 16), 1];
    }
    const m = c.match(/rgba?\(([^)]+)\)/);
    if (!m) return [0, 0, 0, 1];
    const p = m[1].split(/[\s,\/]+/).filter(Boolean).map(Number);
    return [p[0], p[1], p[2], p[3] ?? 1];
  }
  function over(fg, bg) {
    const a = fg[3];
    return [fg[0] * a + bg[0] * (1 - a), fg[1] * a + bg[1] * (1 - a), fg[2] * a + bg[2] * (1 - a), 1];
  }
  function lum(c) {
    const f = (v) => {
      v /= 255;
      return v <= 0.03928 ? v / 12.92 : Math.pow((v + 0.055) / 1.055, 2.4);
    };
    return 0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2]);
  }
  function ratio(fg, bg) {
    const b = parse(bg);
    const f = over(parse(fg), b);
    const l1 = lum(f), l2 = lum(b);
    return (Math.max(l1, l2) + 0.05) / (Math.min(l1, l2) + 0.05);
  }
  function hex(c) {
    const p = parse(c);
    return '#' + p.slice(0, 3).map((v) => Math.round(v).toString(16).padStart(2, '0')).join('').toUpperCase();
  }
  return { ratio, parse, hex };
})();

// CSS 변수로 쓴다. 테마가 바뀌면 색만 다시 쓴다.
function applyTokens(theme) {
  const r = document.documentElement.style;
  r.setProperty('--f-ui', TOKENS.font.ui);
  r.setProperty('--f-mono', TOKENS.font.mono);
  for (const t of TOKENS.type) {
    const fam = t.mono ? 'var(--f-mono)' : 'var(--f-ui)';
    r.setProperty(`--t-${t.css}`, `${t.weight} ${t.size}px/${t.line}px ${fam}`);
    r.setProperty(`--t-${t.css}-track`, `${t.track}px`);
  }
  for (const s of TOKENS.space) r.setProperty(`--${s.name.toLowerCase().replace('_', '-')}`, `${s.v}px`);
  for (const s of TOKENS.size) r.setProperty(`--${s.css}`, `${s.v}px`);
  for (const s of TOKENS.radius) r.setProperty(`--r-${s.css}`, `${s.v}px`);
  const c = TOKENS.color[theme];
  for (const [k, v] of Object.entries(c)) r.setProperty(`--c-${k.replace(/[A-Z]/g, (m) => '-' + m.toLowerCase())}`, v);
}
