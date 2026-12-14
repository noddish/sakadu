// 시안용 가짜 파일 목록. 실제 앱은 디스크를 읽는다. 사진은 그림 파일 대신 SVG로 그린 풍경이다.
'use strict';

const FS = (() => {
  const KB = 1000, MB = KB * 1000, GB = MB * 1000;
  let seq = 0;

  // ── 풍경 그림 (사진 자리) ────────────────────────────────
  const LAND = {
    '겨울 한라산': { sky: ['#7FA6D9', '#E3EAF3'], h1: '#AFC0D4', h2: '#E8EDF4', snow: true },
    '별밤 캠핑': { sky: ['#0D1530', '#27385F'], moon: [118, 26, 8], h1: '#18203A', h2: '#0A0F1E', stars: true },
    '비자림 안개': { sky: ['#C9D3D1', '#ECEFEE'], h1: '#9DB0A8', h2: '#5E7A6E', trees: true },
    '성산 일출': { sky: ['#4B2C4C', '#E57A62'], sun: [112, 70, 15, '#FFD3A0'], h1: '#3A2840', water: '#6A3651' },
    '오름 억새': { sky: ['#E5AE85', '#F7DEC6'], sun: [122, 38, 10, '#FFF3E2'], h1: '#9C6A4F', h2: '#C9A06F', grass: true },
    '우도 바다': { sky: ['#4FA8E8', '#C4E8F8'], sun: [118, 28, 9, '#FFFFFF'], h1: '#62C3BD', water: '#1FB2B6' },
    '한라산 능선': { sky: ['#AFC4E2', '#F2DDD8'], h1: '#7E8FAF', h2: '#A9B7CB' },
    '협재 노을': { sky: ['#3C2143', '#F07A42'], sun: [80, 84, 13, '#FFD28E'], h1: '#2E1B33', water: '#5A2840' },
    '귤밭 산책': { sky: ['#9FD0F0', '#E9F5FB'], h1: '#5F9E5A', h2: '#3F7A3E', fruit: true },
    '가족 바다': { sky: ['#78B9EA', '#D8EEF9'], sun: [40, 30, 9, '#FFFFFF'], water: '#2D8FC4', h1: '#E9D9B5' },
  };

  function rand(seed) {
    let s = seed;
    return () => ((s = (s * 9301 + 49297) % 233280) / 233280);
  }

  function landSVG(key) {
    const p = LAND[key];
    const r = rand(key.length * 97 + key.charCodeAt(0));
    const o = [
      '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 160 120" preserveAspectRatio="xMidYMid slice">',
      `<defs><linearGradient id="g" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${p.sky[0]}"/><stop offset="1" stop-color="${p.sky[1]}"/></linearGradient></defs>`,
      '<rect width="160" height="120" fill="url(#g)"/>',
    ];
    if (p.stars) for (let i = 0; i < 26; i++) o.push(`<circle cx="${(r() * 160).toFixed(1)}" cy="${(r() * 60).toFixed(1)}" r="${(0.4 + r() * 0.7).toFixed(2)}" fill="#fff" opacity="${(0.5 + r() * 0.5).toFixed(2)}"/>`);
    if (p.moon) o.push(`<circle cx="${p.moon[0]}" cy="${p.moon[1]}" r="${p.moon[2] * 2.4}" fill="#F4F1E2" opacity=".12"/><circle cx="${p.moon[0]}" cy="${p.moon[1]}" r="${p.moon[2]}" fill="#F4F1E2"/>`);
    if (p.sun) o.push(`<circle cx="${p.sun[0]}" cy="${p.sun[1]}" r="${p.sun[2] * 2.6}" fill="${p.sun[3]}" opacity=".22"/><circle cx="${p.sun[0]}" cy="${p.sun[1]}" r="${p.sun[2]}" fill="${p.sun[3]}"/>`);
    o.push(`<path d="M0 76 L20 62 L36 70 L58 46 L80 66 L100 55 L122 71 L142 58 L160 66 V120 H0Z" fill="${p.h1}"/>`);
    if (p.snow) o.push('<path d="M51 53 L58 46 L65 54 L61 52 L58 56 L55 52Z" fill="#fff"/><path d="M96 58 L100 55 L104 59 L100 58Z" fill="#fff"/>');
    if (p.water) {
      o.push(`<rect y="84" width="160" height="36" fill="${p.water}"/>`);
      if (p.sun) for (let i = 0; i < 6; i++) o.push(`<rect x="${p.sun[0] - 14 + i * 2}" y="${88 + i * 5}" width="${28 - i * 4}" height="1.6" rx=".8" fill="${p.sun[3]}" opacity=".55"/>`);
    }
    if (p.h2) o.push(`<path d="M0 92 Q32 76 62 88 T124 84 T160 90 V120 H0Z" fill="${p.h2}"/>`);
    if (p.trees) for (let i = 0; i < 14; i++) { const x = i * 12 + r() * 6, h = 16 + r() * 14; o.push(`<path d="M${x} 104 L${x + 5} ${104 - h} L${x + 10} 104Z" fill="#3F5A4F" opacity=".85"/>`); }
    if (p.grass) for (let i = 0; i < 40; i++) { const x = r() * 160; o.push(`<path d="M${x} 120 Q${x + 2} 104 ${x + 6} ${96 + r() * 8}" stroke="#E9D3A8" stroke-width=".9" fill="none" opacity=".8"/>`); }
    if (p.fruit) for (let i = 0; i < 16; i++) o.push(`<circle cx="${(r() * 160).toFixed(1)}" cy="${(92 + r() * 24).toFixed(1)}" r="2.2" fill="#F39A2B"/>`);
    o.push('</svg>');
    return 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(o.join(''));
  }

  // 화면 찍은 그림 자리 (데스크탑의 스크린샷)
  function shotSVG() {
    const s = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 160 100"><rect width="160" height="100" fill="#E9EDF2"/><rect x="8" y="8" width="144" height="84" rx="6" fill="#fff"/><rect x="8" y="8" width="38" height="84" rx="6" fill="#F1F3F6"/><g fill="#C9CFD8"><rect x="14" y="20" width="24" height="3" rx="1.5"/><rect x="14" y="28" width="20" height="3" rx="1.5"/><rect x="14" y="36" width="22" height="3" rx="1.5"/></g><g fill="#DDE2E8"><rect x="54" y="20" width="40" height="28" rx="3"/><rect x="100" y="20" width="44" height="28" rx="3"/><rect x="54" y="54" width="40" height="28" rx="3"/></g><rect x="100" y="54" width="44" height="28" rx="3" fill="#BCD4F6"/></svg>';
    return 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(s);
  }

  // ── 파일 종류 ───────────────────────────────────────────
  const KINDS = {
    jpg: ['JPEG 이미지', 'image'], jpeg: ['JPEG 이미지', 'image'], png: ['PNG 이미지', 'image'], heic: ['HEIF 이미지', 'image'],
    pdf: ['PDF 문서', 'page'], docx: ['Microsoft Word 문서', 'page'], xlsx: ['Microsoft Excel 통합 문서', 'page'], pptx: ['Microsoft PowerPoint 프레젠테이션', 'page'],
    hwp: ['한글 문서', 'page'], key: ['Keynote 프레젠테이션', 'page'], psd: ['Photoshop 파일', 'image'],
    md: ['Markdown 문서', 'text'], txt: ['일반 텍스트', 'text'], csv: ['쉼표로 구분된 값', 'text'], rs: ['Rust 소스', 'text'], toml: ['TOML 문서', 'text'],
    zip: ['ZIP 압축', 'zip'], '7z': ['7-Zip 압축', 'zip'], app: ['응용 프로그램', 'app'], '': ['문서', 'other'],
  };
  function kindOf(n) {
    if (n.type === 'folder') return '폴더';
    if (n.type === 'drive') return n.external ? '외장 디스크' : '디스크';
    if (n.type === 'nas') return '네트워크 공유';
    return (KINDS[n.ext] || KINDS[''])[0];
  }
  function previewKind(n) {
    if (n.type !== 'file' && n.type !== 'zip') return null;
    return (KINDS[n.ext] || KINDS[''])[1];
  }

  // ── 만들기 도우미 ───────────────────────────────────────
  function F(name, size, d, extra = {}) {
    const m = name.match(/\.([^.]+)$/);
    const ext = m ? m[1].toLowerCase() : '';
    const n = { id: 'n' + ++seq, name, type: ext === 'app' ? 'app' : 'file', ext, size, mtime: d, ...extra };
    if (!n.thumb && (ext === 'jpg' || ext === 'heic')) {
      const key = name.replace(/\.[^.]+$/, '');
      if (LAND[key]) n.thumb = landSVG(key);
    }
    return n;
  }
  function D(name, children = [], d = '2026-12-01', extra = {}) {
    return { id: 'n' + ++seq, name, type: 'folder', children, mtime: d, ...extra };
  }
  function Z(name, size, d, children) {
    const m = name.match(/\.([^.]+)$/);
    return { id: 'n' + ++seq, name, type: 'zip', ext: m ? m[1].toLowerCase() : 'zip', size, mtime: d, children };
  }

  const TEXT = {
    '맛집 메모.md': '# 제주 맛집 메모\n\n- 고기국수: 아침 8시 전에 가야 줄이 짧아요\n- 협재 근처 카페: 노을 시간 맞춰서\n- 동문시장 야시장: 수요일 쉼\n- 성산 해장국: 일출 보고 바로',
    '회의록_11월.md': '# 11월 운영 회의\n\n참석: 디자인, 개발, 운영\n\n1. 4분기 매출 점검\n2. 맥 버전 일정\n3. 검색 서비스 다시 설치 안내 문구',
    '회의록_12월.md': '# 12월 운영 회의\n\n1. 0.13.0 배포 뒤 반응\n2. 탭 끌어 옮기기 피드백\n3. 맥 화면 시안 검토',
    '설치 메모.txt': '사카두 맥 미리 보기\n- 처음 열 때: 시스템 설정 → 개인정보 보호 및 보안 → 그래도 열기\n- 전체 디스크 접근은 주지 않아도 됨',
    '할 일.md': '- [ ] 항공권 출력\n- [x] 렌터카 예약\n- [ ] 숙소 체크인 시간 확인\n- [ ] 사진 백업',
    '예산.csv': '항목,금액\n숙소,820000\n항공,264000\n렌터카,189000\n식비,450000',
    'README.md': '# Sakadu\n\n폴더 여러 개를 한 창에 띄워 놓고,\n디스크 어디에 있는 파일이든\n이름만 치면 바로 찾는 파일 관리자.',
    'main.rs': 'fn main() {\n    let app = App::new();\n    app.restore_session();\n    app.run();\n}',
    'search.rs': 'pub fn find(q: &Query, names: &NameTree) -> Vec<Hit> {\n    names.iter()\n        .filter(|n| q.matches(n))\n        .take(500)\n        .collect()\n}',
    'Cargo.toml': '[package]\nname = "sakadu"\nversion = "0.13.0"\nedition = "2024"',
    'design-rules.md': '# 사카두 디자인 규칙\n\n1. 바탕은 조용히, 내용이 주인공.\n2. 화면마다 주인공 하나.\n3. 위계는 덜 쓰는 수단부터.',
  };
  function T(name, size, d) {
    return F(name, size, d, { text: TEXT[name] || '' });
  }

  const photos = [
    F('겨울 한라산.jpg', 2.1 * MB, '2026-11-14'), F('별밤 캠핑.jpg', 3.4 * MB, '2026-11-15'), F('비자림 안개.jpg', 1.8 * MB, '2026-11-16'),
    F('성산 일출.jpg', 175 * KB, '2026-11-18'), F('오름 억새.jpg', 2.6 * MB, '2026-11-19'), F('우도 바다.jpg', 1.2 * MB, '2026-11-20'),
    F('한라산 능선.jpg', 2.9 * MB, '2026-11-22'), F('협재 노을.jpg', 1.5 * MB, '2026-11-23'),
  ];

  const sakadu = D('sakadu', [
    D('src', [T('main.rs', 2.4 * KB, '2026-12-02'), F('app.rs', 48 * KB, '2026-12-03'), F('index.rs', 31 * KB, '2026-12-01'), T('search.rs', 12 * KB, '2026-12-04'), F('archive.rs', 22 * KB, '2026-11-30')], '2026-12-04'),
    D('docs', [T('design-rules.md', 9.8 * KB, '2026-11-25'), F('macos-test.md', 14 * KB, '2026-12-01'), F('screenshot-main.png', 143 * KB, '2026-11-20', { thumb: shotSVG() })], '2026-12-01'),
    T('Cargo.toml', 1.9 * KB, '2026-12-02'), T('README.md', 7.2 * KB, '2026-12-02'), F('LICENSE', 35 * KB, '2026-10-01'),
  ], '2026-12-04');

  const home = D('home', [
    D('데스크탑', [F('스크린샷 2026-12-05 오후 3.12.png', 412 * KB, '2026-12-05', { thumb: shotSVG() }), T('할 일.md', 180, '2026-12-06')], '2026-12-06'),
    D('다운로드', [
      Z('sakadu-0.13.0-mac.zip', 9.8 * MB, '2026-12-02', [F('Sakadu.app', 21 * MB, '2026-12-02'), F('README.txt', 2 * KB, '2026-12-02'), F('LICENSE', 35 * KB, '2026-12-02')]),
      F('제주 항공권.pdf', 186 * KB, '2026-11-02'), F('렌터카 예약 확인.pdf', 92 * KB, '2026-11-03'),
      F('IMG_2041.heic', 2.8 * MB, '2026-11-24', { thumb: landSVG('귤밭 산책') }), T('설치 메모.txt', 640, '2026-12-02'),
      Z('여행 사진 원본.7z', 1.4 * GB, '2026-11-26', [F('DSC_0001.jpg', 8.1 * MB, '2026-11-14', { thumb: landSVG('겨울 한라산') }), F('DSC_0002.jpg', 7.6 * MB, '2026-11-18', { thumb: landSVG('성산 일출') })]),
    ], '2026-12-02'),
    D('문서', [
      D('계약서', [F('임대차 계약서.pdf', 1.2 * MB, '2026-09-30'), F('디자인 용역 계약서.hwp', 88 * KB, '2026-10-12')], '2026-10-12'),
      D('회의록', [T('회의록_11월.md', 3.1 * KB, '2026-11-28'), T('회의록_12월.md', 2.2 * KB, '2026-12-05')], '2026-12-05'),
      F('이력서.docx', 54 * KB, '2026-08-21'), F('가계부 2026.xlsx', 96 * KB, '2026-12-01'),
      T('맛집 메모.md', 1.1 * KB, '2026-11-12'), F('숙소 안내.pdf', 640 * KB, '2026-11-10'),
    ], '2026-12-05'),
    D('사진', [
      D('제주살이', photos, '2026-11-23'),
      D('가족', [F('가족 바다.jpg', 3.2 * MB, '2026-08-15'), F('귤밭 산책.jpg', 2.4 * MB, '2026-10-30')], '2026-10-30'),
      D('스크린샷', [], '2026-12-05'),
    ], '2026-11-23'),
    D('업무', [
      D('2026 4분기', [
        F('4분기_사업계획.pptx', 2.4 * MB, '2026-10-28'), F('매출_분석_10월.xlsx', 182 * KB, '2026-11-02'), T('예산.csv', 66, '2026-10-30'),
        F('제주살이_휴가.docx', 23 * KB, '2026-10-08'), F('주간보고_11월.docx', 54 * KB, '2026-11-03'), F('출장비_정산.xlsx', 31 * KB, '2026-10-22'),
        T('회의록_11월.md', 278, '2026-11-03'),
      ], '2026-11-03'),
      D('2027 계획', [F('2027 목표.key', 4.6 * MB, '2026-12-04'), F('채용 계획.xlsx', 44 * KB, '2026-12-03')], '2026-12-04'),
    ], '2026-12-04'),
    D('프로젝트', [sakadu, D('포트폴리오', [F('포스터 시안.psd', 38 * MB, '2026-09-02', { thumb: landSVG('한라산 능선') })], '2026-09-02')], '2026-12-04'),
  ], '2026-12-06');

  const apps = D('응용 프로그램', [F('Sakadu.app', 21 * MB, '2026-12-02'), F('Keynote.app', 640 * MB, '2026-11-01'), F('Numbers.app', 520 * MB, '2026-11-01'), F('미리보기.app', 12 * MB, '2026-10-01')], '2026-12-02');

  const roots = [
    { id: 'n' + ++seq, name: 'Macintosh HD', type: 'drive', total: 494 * GB, used: 301 * GB, children: [apps, D('사용자', [home], '2026-12-06'), D('시스템', [], '2026-10-01')], mtime: '2026-12-06' },
    { id: 'n' + ++seq, name: 'SAKADU USB', type: 'drive', external: true, total: 31.9 * GB, used: 6.8 * GB, children: [D('백업 2026-11', [F('사진 백업.zip', 2.1 * GB, '2026-11-30')], '2026-11-30'), F('발표자료.key', 12 * MB, '2026-11-28')], mtime: '2026-11-30' },
    { id: 'n' + ++seq, name: '팀 NAS', type: 'nas', offline: true, lastSeen: '12월 5일 오후 6:20', children: [D('디자인 자료', [], '2026-12-01'), D('2026 행사 사진', [], '2026-11-20'), F('공용 일정.xlsx', 61 * KB, '2026-12-04')], mtime: '2026-12-05' },
  ];

  // ── 경로 ───────────────────────────────────────────────
  // 홈 아래는 '~/…', 디스크는 '/Volumes/이름/…'처럼 맥 경로로 쓴다.
  const byPath = new Map();
  const byId = new Map();
  function index() {
    byPath.clear();
    byId.clear();
    function walk(n, path, parent) {
      n.path = path;
      n.parent = parent;
      byPath.set(path, n);
      byId.set(n.id, n);
      for (const c of n.children || []) walk(c, path === '/' ? '/' + c.name : path + '/' + c.name, n);
    }
    walk(home, '~', null);
    for (const r of roots) {
      const base = r.type === 'nas' ? 'smb://' + r.name : r.name === 'Macintosh HD' ? '/' : '/Volumes/' + r.name;
      r.path = base;
      r.parent = null;
      byPath.set(base, r);
      byId.set(r.id, r);
      for (const c of r.children) {
        if (c.name === '사용자') {
          c.path = '/사용자';
          c.parent = r;
          byPath.set(c.path, c);
          byId.set(c.id, c);
          home.parent = c;
          continue;
        }
        walk(c, (base === '/' ? '' : base) + '/' + c.name, r);
      }
    }
  }
  index();

  // 경로 조각 (경로 막대용). 홈 아래면 홈에서 시작한다.
  function crumbs(n) {
    const out = [];
    let cur = n;
    while (cur) {
      out.unshift(cur);
      if (cur === home) break;
      cur = cur.parent;
    }
    return out;
  }

  function isInsideZip(n) {
    let cur = n;
    while (cur) {
      if (cur.type === 'zip') return cur;
      cur = cur.parent;
    }
    return null;
  }

  function all() {
    return [...byId.values()];
  }

  return { home, roots, apps, byPath, byId, index, crumbs, kindOf, previewKind, isInsideZip, all, landSVG, KB, MB, GB };
})();
