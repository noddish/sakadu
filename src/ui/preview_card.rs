//! 자동 미리 보기 카드: 미리 볼 수 있는 파일(그림·글)을 고르면 칸 위에 뜨는 작은 카드.
//! 자리 계산과 그리기를 Windows와 맥이 함께 쓴다. 그림을 읽어 그리는 것과 글을 읽는 것은 각 앱이 한다.
//! 카드는 지금 칸이 아닌 칸의 오른쪽 아래에 놓여, 고른 파일의 이름을 가리지 않는다.
//! 칸이 하나뿐이면 그 칸의 오른쪽 아래에 놓인다 (이름 열이 보일 만큼 넓을 때만)

use super::glyph::*;
use super::*;
use crate::palette::alpha;

/// 그림으로 읽어 미리 보는 파일의 확장자 (카드와 미리 보기 창, 두 앱이 같이 쓴다)
pub const IMAGE_EXTS: &[&str] = &["jpg", "jpeg", "jfif", "png", "gif", "bmp", "dib", "webp", "heic", "heif", "avif", "tif", "tiff", "ico"];
/// 글로 읽어 미리 보는 파일의 확장자
pub const TEXT_EXTS: &[&str] = &[
    "txt", "log", "md", "markdown", "csv", "tsv", "json", "jsonc", "xml", "yaml", "yml", "toml", "ini", "cfg", "conf", "config", "env",
    "gitignore", "editorconfig", "properties", "rs", "c", "h", "cpp", "hpp", "cc", "cs", "java", "kt", "kts", "go", "py", "rb", "php",
    "js", "mjs", "cjs", "ts", "tsx", "jsx", "css", "scss", "less", "html", "htm", "vue", "svelte", "sql", "sh", "bash", "zsh", "ps1",
    "psm1", "bat", "cmd", "lua", "r", "swift", "dart", "gradle", "cmake", "srt", "vtt", "nfo", "reg", "lock", "jsonl", "ndjson", "cts", "mts",
    "eslintrc", "prettierrc", "babelrc", "nycrc", "npmrc", "nvmrc", "gitattributes", "gitkeep", "npmignore", "eslintignore", "dockerignore", "patch",
    "diff", "rst", "tex", "bib", "pyi", "pyx", "proto", "graphql", "gql", "vb", "vbs", "xaml", "plist", "sample", "template", "example",
];

pub const CARD_W: f32 = 288.0;
/// 카드와 칸 모서리 사이
pub const CARD_MARGIN: f32 = 24.0;
/// 작은 카드의 그림·글 자리 높이
const BODY_H: f32 = 184.0;
/// 아래쪽 이름 줄 (이름, 종류·크기, 크게 보기·닫기 단추)
const FOOT_H: f32 = 56.0;
const BTN: f32 = 28.0;
/// 카드가 이보다 좁아지면 놓지 않는다
const MIN_W: f32 = 200.0;
/// 지금 칸에 카드를 놓을 때 왼쪽에 남겨야 하는 폭 (고른 파일의 이름이 보이게)
const NAME_ROOM: f32 = 200.0;
/// 다른 칸에 작은 카드를 놓을 때 왼쪽에 남기려는 폭 (그 칸의 아이콘과 이름 앞부분이 보이게). 좁은 칸에서는 카드를 OTHER_MIN_W까지 줄여 남긴다
const OTHER_ROOM: f32 = 96.0;
/// 다른 칸의 이름 자리를 남기려고 줄일 때의 가장 좁은 카드 폭 (이름 줄의 단추 둘과 이름 몇 글자가 들어간다)
const OTHER_MIN_W: f32 = 160.0;

/// 카드의 자리
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CardGeom {
    /// 카드가 놓인 칸
    pub host: usize,
    pub card: R,
    /// 그림·글 자리
    pub body: R,
    /// 이름 줄
    pub foot: R,
    pub expand: R,
    pub close: R,
}

/// panes: 보이는 칸(번호, 자리), active: 지금 칸(고른 파일이 있는 칸), large: 크게 보기(놓인 칸을 채운다. 지금 칸이면 이름 자리는 남긴다).
/// 놓을 만한 칸이 없으면(좁거나 낮으면) None
pub fn card_geom(panes: &[(usize, R)], active: usize, large: bool) -> Option<CardGeom> {
    // 칸 아래쪽 줄(개수·보기 단추)은 가리지 않는다: 그 위까지를 칸으로 본다 (아래쪽 줄이 없는 짜임이면 칸 그대로)
    let panes: Vec<(usize, R)> = panes.iter().map(|&(i, r)| (i, R::new(r.l, r.t, r.r, geom(r).foot.t))).collect();
    let small_h = BODY_H + FOOT_H;
    let fits = |r: &R, own: bool| r.w() >= MIN_W + 2.0 * CARD_MARGIN + if own { NAME_ROOM } else { 0.0 } && r.h() >= small_h + 2.0 * CARD_MARGIN;
    // 다른 칸 가운데 창의 오른쪽 아래에 가장 가까운 칸: 아래쪽이 먼저, 그다음 오른쪽
    let mut others: Vec<&(usize, R)> = panes.iter().filter(|(i, r)| *i != active && fits(r, false)).collect();
    others.sort_by(|a, b| (b.1.b, b.1.r).partial_cmp(&(a.1.b, a.1.r)).unwrap_or(std::cmp::Ordering::Equal));
    let (host, r) = *others.first().copied().or_else(|| panes.iter().find(|(i, r)| *i == active && fits(r, true)))?;
    // 지금 칸에 놓을 때는 왼쪽의 이름 자리를 늘 남긴다: 작은 카드는 그만큼 좁아지고, 큰 카드도 이름 자리 오른쪽만 채운다
    // (고른 파일의 이름이 보이고, 이름을 눌러 다른 파일로 옮겨 갈 수 있게)
    let left = r.l + CARD_MARGIN + if host == active { NAME_ROOM } else { 0.0 };
    let card = if large {
        R::new(left, r.t + CARD_MARGIN, r.r - CARD_MARGIN, r.b - CARD_MARGIN)
    } else {
        let avail = r.r - CARD_MARGIN - left;
        // 다른 칸이 좁으면 카드가 그 칸의 목록을 다 덮지 않게 줄인다
        let w = if host == active { CARD_W.min(avail) } else { CARD_W.min((avail - OTHER_ROOM).max(OTHER_MIN_W)).min(avail) };
        R::new(r.r - CARD_MARGIN - w, r.b - CARD_MARGIN - small_h, r.r - CARD_MARGIN, r.b - CARD_MARGIN)
    };
    let foot = R::new(card.l, card.b - FOOT_H, card.r, card.b);
    let body = R::new(card.l, card.t, card.r, foot.t);
    let bt = foot.t + (FOOT_H - BTN) / 2.0;
    let close = R::new(card.r - 12.0 - BTN, bt, card.r - 12.0, bt + BTN);
    let expand = R::new(close.l - 8.0 - BTN, bt, close.l - 8.0, bt + BTN);
    Some(CardGeom { host, card, body, foot, expand, close })
}

/// 카드에서 마우스가 올라간 곳
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CardHover {
    None,
    Expand,
    Close,
}

/// 카드에 보일 내용
pub enum CardBody<'a> {
    /// 그림 (CardArt::image가 그린다). 아직 그리지 못하면 note를 보인다
    Image,
    /// 글 파일의 앞부분
    Text(&'a str),
}

/// 카드를 그리는 데 필요한 것 (앱이 자기 상태로 채운다)
pub struct CardScene<'a> {
    pub geom: &'a CardGeom,
    pub name: &'a str,
    /// 종류와 크기 ("PNG 이미지 · 248 KB")
    pub detail: &'a str,
    pub body: CardBody<'a>,
    /// 그림을 그리지 못했을 때 보일 글 ("불러오는 중…", "미리 볼 수 없어요"). 없으면 비워 둔다
    pub note: Option<&'a str>,
    pub large: bool,
    pub hover: CardHover,
}

/// 그림을 그리는 쪽 (Windows: 셸 썸네일, 맥: 읽어 둔 그림)
pub trait CardArt<G: Canvas> {
    /// 그림을 r 안에 비율을 지켜 가운데에 그린다. 아직 없으면(읽는 중이거나 읽지 못했으면) false
    fn image(&mut self, g: &mut G, r: R) -> bool;
}

pub fn paint_preview_card<G: Canvas>(g: &mut G, art: &mut impl CardArt<G>, t: &Theme, s: &CardScene) {
    let t = *t;
    let m = s.geom;
    if !t.high_contrast {
        soft_shadow(g, m.card, RADIUS, 20.0, 0.22, t.dark);
    }
    g.fill_round(m.card, RADIUS, t.pane);
    if t.high_contrast || t.dark {
        g.stroke_round(m.card.inset(0.5, 0.5), RADIUS, t.pane_border, 1.0);
    }
    // 그림·글 자리: 카드 가장자리에서 12만큼 안쪽
    let inner = R::new(m.body.l + 12.0, m.body.t + 12.0, m.body.r - 12.0, m.body.b - 8.0);
    match s.body {
        CardBody::Image => {
            if !art.image(g, inner)
                && let Some(note) = s.note
            {
                g.text(note, inner, Font::Hint, t.faint);
            }
        }
        CardBody::Text(text) => {
            g.fill_round(inner, 8.0, t.field);
            g.clip(inner.inset(1.0, 1.0));
            g.text(text, R::new(inner.l + 12.0, inner.t + 8.0, inner.r - 8.0, inner.b + 400.0), Font::Mono, t.text);
            g.unclip();
        }
    }
    // 이름 줄: 이름, 종류·크기, 단추
    g.fill(R::new(m.card.l, m.foot.t, m.card.r, m.foot.t + 1.0), divider(&t));
    let text_r = m.expand.l - 8.0;
    g.text(s.name, R::new(m.foot.l + 16.0, m.foot.t + 9.0, text_r, m.foot.t + 29.0), Font::Strong, t.text);
    g.text(s.detail, R::new(m.foot.l + 16.0, m.foot.t + 29.0, text_r, m.foot.t + 47.0), Font::Small, t.dim);
    for (r, glyph, h) in [(m.expand, if s.large { G_SHRINK } else { G_EXPAND }, CardHover::Expand), (m.close, G_CLOSE, CardHover::Close)] {
        let hot = s.hover == h;
        if t.high_contrast {
            g.stroke_round(r.inset(0.5, 0.5), BTN / 2.0, if hot { t.focus } else { t.border }, 1.0);
        } else {
            g.fill_round(r, BTN / 2.0, alpha(t.text, if hot { 0.12 } else { 0.05 }));
        }
        g.glyph_font(glyph, r, Font::GlyphMid, if hot { t.text } else { t.dim });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 다른 칸이 좁으면 작은 카드를 줄여 그 칸의 이름 자리를 남긴다 (가장 좁은 폭까지만). 넓은 칸에서는 제 폭이다
    #[test]
    fn small_card_shrinks_in_a_narrow_other_pane() {
        let pane = |w: f32| vec![(0, R::new(0.0, 0.0, 400.0, 600.0)), (1, R::new(408.0, 0.0, 408.0 + w, 600.0))];
        let card = |w: f32| card_geom(&pane(w), 0, false).unwrap().card;
        assert_eq!(card(600.0).w(), CARD_W);
        assert_eq!(card(CARD_W + OTHER_ROOM + 2.0 * CARD_MARGIN).w(), CARD_W);
        let narrow = card(310.0);
        assert_eq!(narrow.w(), 310.0 - 2.0 * CARD_MARGIN - OTHER_ROOM);
        assert_eq!(card(MIN_W + 2.0 * CARD_MARGIN).w(), OTHER_MIN_W, "the narrowest pane that takes a card");
        assert_eq!(narrow.r, 408.0 + 310.0 - CARD_MARGIN);
        assert_eq!(narrow.l - 408.0, CARD_MARGIN + OTHER_ROOM, "room for names: {narrow:?}");
        // 크게 보기는 전처럼 칸을 채운다
        assert_eq!(card_geom(&pane(310.0), 0, true).unwrap().card.w(), 310.0 - 2.0 * CARD_MARGIN);
    }

    fn panes(layout: Layout) -> Vec<(usize, R)> {
        pane_rects(R::new(272.0, 52.0, 1256.0, 804.0), (0.5, 0.5), layout)
    }

    fn rect_of(p: &[(usize, R)], i: usize) -> R {
        p.iter().find(|(k, _)| *k == i).unwrap().1
    }

    /// 두 칸: 카드는 지금 칸이 아닌 칸의 오른쪽 아래에, 모서리(아래쪽 줄이 있으면 그 위)에서 24 떨어져 놓인다
    #[test]
    fn card_sits_in_the_other_pane_bottom_right() {
        let p = panes(Layout::TwoV);
        let m = card_geom(&p, 0, false).unwrap();
        let host = rect_of(&p, 1);
        assert_eq!(m.host, 1);
        assert_eq!((m.card.r, m.card.b, m.card.w()), (host.r - CARD_MARGIN, geom(host).foot.t - CARD_MARGIN, CARD_W));
        // 보기 방식 단추가 아래쪽 줄에 있는 짜임(Windows)에서만: 예전 짜임에서는 단추가 경로 줄에 있어 카드가 그 아래에 놓인다
        if crate::ui::Chrome::PLATFORM.foot {
            assert!(m.card.b < geom(host).view.t, "the card keeps the view button in the foot row clear");
        }
        // 그림 자리와 이름 줄이 카드를 위아래로 나누고, 단추는 이름 줄 안에서 겹치지 않는다
        assert_eq!((m.body.t, m.body.b, m.foot.b), (m.card.t, m.foot.t, m.card.b));
        assert!(m.expand.r <= m.close.l && m.close.r <= m.card.r && m.expand.t >= m.foot.t && m.expand.b <= m.foot.b);
        // 지금 칸이 오른쪽이면 왼쪽 칸으로 비켜난다
        assert_eq!(card_geom(&p, 1, false).unwrap().host, 0);
    }

    /// 칸이 여럿이면 창의 오른쪽 아래에 가장 가까운 다른 칸에 놓인다
    #[test]
    fn card_moves_aside_when_the_active_pane_is_in_the_corner() {
        // 네 칸: 0 왼쪽 위, 1 오른쪽 위, 2 왼쪽 아래, 3 오른쪽 아래
        let p = panes(Layout::Four);
        let corner = p.iter().max_by(|a, b| (a.1.b, a.1.r).partial_cmp(&(b.1.b, b.1.r)).unwrap()).unwrap().0;
        for active in 0..4 {
            let m = card_geom(&p, active, false).unwrap();
            assert_ne!(m.host, active);
            if active != corner {
                assert_eq!(m.host, corner, "active {active}");
            } else {
                // 지금 칸이 오른쪽 아래면 같은 줄의 왼쪽 칸으로
                let host = rect_of(&p, m.host);
                assert_eq!(host.b, rect_of(&p, corner).b);
                assert!(host.r < rect_of(&p, corner).r);
            }
        }
        // 세 칸(왼쪽 큰 칸, 오른쪽 위아래): 오른쪽 아래가 지금 칸이면 왼쪽 큰 칸으로
        let p = panes(Layout::Three);
        let corner = p.iter().max_by(|a, b| (a.1.b, a.1.r).partial_cmp(&(b.1.b, b.1.r)).unwrap()).unwrap().0;
        let big = p.iter().min_by(|a, b| a.1.l.partial_cmp(&b.1.l).unwrap()).unwrap().0;
        assert_eq!(card_geom(&p, corner, false).unwrap().host, big);
        // 위아래 두 칸: 아래가 지금 칸이면 위 칸으로
        let p = panes(Layout::TwoH);
        assert_eq!(card_geom(&p, 1, false).unwrap().host, 0);
    }

    /// 한 칸: 넓으면 그 칸의 오른쪽 아래에 놓여 왼쪽에 이름 자리가 남고, 좁거나 낮으면 놓지 않는다
    #[test]
    fn single_pane_keeps_room_for_names_or_shows_no_card() {
        let wide = [(0usize, R::new(52.0, 52.0, 1256.0, 804.0))];
        let m = card_geom(&wide, 0, false).unwrap();
        assert_eq!(m.host, 0);
        assert!(m.card.l - wide[0].1.l >= NAME_ROOM);
        assert_eq!(card_geom(&[(0, R::new(52.0, 52.0, 452.0, 804.0))], 0, false), None, "too narrow to keep the names visible");
        // 겨우 들어가는 폭(448~511): 카드가 좁아져 이름 자리를 남긴다. 크게 봐도 이름 자리는 남는다
        for w in [448.0, 460.0, 511.0, 512.0, 700.0] {
            let pane = R::new(52.0, 52.0, 52.0 + w, 804.0);
            for large in [false, true] {
                let m = card_geom(&[(0, pane)], 0, large).unwrap();
                assert!(m.card.l - pane.l >= NAME_ROOM + CARD_MARGIN, "w={w} large={large}: {}", m.card.l - pane.l);
                assert!(m.card.w() >= MIN_W && m.card.r == pane.r - CARD_MARGIN, "w={w} large={large}");
            }
        }
        assert_eq!(card_geom(&[(0, R::new(52.0, 52.0, 1256.0, 300.0))], 0, false), None, "too short");
        // 좁은 다른 칸에는 카드가 더 줄어든다 (그 칸의 이름 자리를 남기려고, 가장 좁은 폭 160까지)
        let narrow = [(0usize, R::new(52.0, 52.0, 700.0, 804.0)), (1usize, R::new(708.0, 52.0, 968.0, 804.0))];
        let m = card_geom(&narrow, 0, false).unwrap();
        assert_eq!((m.host, m.card.w()), (1, 260.0 - 2.0 * CARD_MARGIN - 52.0));
    }

    /// 크게 보기: 놓인 칸을 여백만 남기고 채운다 (아래쪽 줄은 남긴다)
    #[test]
    fn large_card_fills_its_pane() {
        let p = panes(Layout::TwoV);
        let small = card_geom(&p, 0, false).unwrap();
        let large = card_geom(&p, 0, true).unwrap();
        assert_eq!(large.host, small.host);
        let host = rect_of(&p, 1);
        assert_eq!(large.card, R::new(host.l, host.t, host.r, geom(host).foot.t).inset(CARD_MARGIN, CARD_MARGIN));
        assert!(large.body.h() > small.body.h() && large.foot.h() == small.foot.h());
    }
}
