//! 엑셀 통합 문서(xlsx·xlsm·xltx·xltm)를 쪽으로 나눠 그린다.
//!
//! gridcraft로 읽어 칸마다 보이는 모양(칸 서식에 표 스타일·조건부 서식을 얹은 것)과 표시 글자를 얻는다.
//! 칸 글자는 deckcraft의 표 칸 글자 배치로 놓고, 바탕·눈금선·테두리와 함께 vello_cpu로 그린다.
//! 쪽은 인쇄 설정이 아니라 시트 화면 그대로다: 쓰인 범위를 열 묶음(쪽 폭)과 행 묶음(쪽 높이)으로 잘라
//! 위에서 아래로 다 본 뒤 오른쪽 열 묶음으로 넘어간다 (엑셀 인쇄의 기본 차례와 같다).
//! 그림·차트·도형은 그리지 않는다: 있으면 `drawings`로 알려 sakadu.exe가 미리 보기 처리기를 고르게 한다.
//!
//! 길이는 모두 시트 픽셀(96dpi, 곧 DIP)이다. 바탕·선은 장치 픽셀에 맞춰 사각형으로 칠해 번지지 않게 한다.

use std::collections::HashMap;
use std::ops::Range;

use deckcraft_model::text::{Align, Anchor, AutoFit, BodyProps, ParaProps, RunKind, Strike};
use deckcraft_model::{ColorRef, Fill as TextFill, Paragraph, Rgba, Run, RunProps, Shape, TextBody};
use deckcraft_text::{NoFields, Opts, TextLayout};
use gridcraft_engine::cf::{CfCache, CfLook};
use gridcraft_engine::core::{CellRef, Value};
use gridcraft_engine::model::{BorderLine, BorderStyle, Color, HAlign, PatternType, Sheet, Style, Underline, VAlign, Visibility, Workbook};
use vello_cpu::kurbo::{Affine, BezPath, Rect, Shape as _, Stroke};
use vello_cpu::peniko::Color as Paint;
use vello_cpu::{PixmapMut, RenderContext, RenderSettings, Resources};

/// 쪽 둘레의 흰 여백
const MARGIN: f32 = 16.0;
/// 시트가 여럿일 때 쪽 위에 시트 이름을 적는 띠
const LABEL_H: f32 = 30.0;
/// 쪽에 담는 칸 폭의 하한: 좁은 시트도 이 폭의 쪽에 그려, 훑어보기가 창 폭에 맞출 때 글자가 부풀지 않게 한다.
/// 내용이 이보다 좁으면 오른쪽 빈 열을 이어 붙여 시트처럼 보이게 한다
const MIN_W: f32 = 1000.0;
/// 쪽 하나에 담는 칸 폭의 상한: 넘으면 열 묶음을 나눈다
const MAX_W: f32 = 1800.0;
/// 쪽 하나에 담는 행 높이의 상한
const MAX_H: f32 = 1400.0;
/// 내용이 적은 시트도 이 높이까지는 빈 행을 이어 그린다
const MIN_H: f32 = 600.0;
/// 시트 하나에서 그리는 행·열 수의 상한 (넘는 부분은 그리지 않는다)
const MAX_ROWS: usize = 2000;
const MAX_COLS: usize = 200;
/// 통합 문서 하나의 쪽 수 상한
const MAX_PAGES: usize = 200;
/// 칸 안쪽 여백과 들여쓰기 한 단 (gridcraft 인쇄와 같다)
const PAD: f32 = 2.0;
const INDENT: f32 = 9.0;
/// 눈금선 색 (엑셀 기본)
const GRID: [u8; 3] = [0xD9, 0xD9, 0xD9];
/// 줄바꿈 없는 글자를 잴 때 쓰는 넉넉한 폭
const WIDE: f64 = 100_000.0;

/// 시트 하나에서 그릴 행·열: 보이는 줄만, 앞에서부터 쌓은 위치와 함께
struct Grid {
    si: usize,
    rows: Vec<u32>,
    /// rows[i]의 위쪽 위치와 끝에 전체 높이 (rows.len() + 1개)
    ys: Vec<f32>,
    cols: Vec<u32>,
    xs: Vec<f32>,
}

struct Page {
    grid: usize,
    /// grid.rows·grid.cols 안의 차례
    rows: Range<usize>,
    cols: Range<usize>,
    label: Option<String>,
    w: f32,
    h: f32,
}

pub struct Book {
    wb: Workbook,
    grids: Vec<Grid>,
    pages: Vec<Page>,
    /// 보이는 시트에 그림·차트·도형이 있다 (이 도우미는 그리지 않는다)
    pub drawings: bool,
    /// 글자 배치에 쓰는 빈 발표 자료 (deckcraft가 글꼴·색을 푸는 맥락)
    deck: deckcraft_model::Presentation,
    slide: deckcraft_model::Slide,
}

impl Book {
    pub fn open(bytes: &[u8]) -> Result<Book, String> {
        // 큰 시트는 그릴 앞부분만 남겨 읽는다 (fit_rows가 보는 행 수만큼). 그렇게 읽지 못하면 받은 그대로 읽는다
        let trimmed = crate::trim::trim(bytes, MAX_ROWS * 2).and_then(|b| gridcraft_xlsx::read_xlsx(&b).ok());
        let (mut wb, _) = match trimmed {
            Some(read) => read,
            None => gridcraft_xlsx::read_xlsx(bytes).map_err(|e| format!("{e:?}"))?,
        };
        let shown: Vec<usize> = (0..wb.sheets.len()).filter(|&si| wb.sheets[si].visibility == Visibility::Visible).collect();
        for &si in &shown {
            fit_rows(&mut wb, si);
        }
        let drawings = shown.iter().any(|&si| {
            let sh = &wb.sheets[si];
            !(sh.charts.is_empty() && sh.images.is_empty() && sh.shapes.is_empty() && sh.cell_pictures.is_empty())
        });
        let mut grids: Vec<Grid> = shown.iter().filter_map(|&si| grid(&wb.sheets[si], si, false)).collect();
        if grids.is_empty() {
            // 모든 시트가 비었으면 첫 시트의 빈 눈금이라도 보여 준다
            grids.extend(shown.first().and_then(|&si| grid(&wb.sheets[si], si, true)));
        }
        let pages = paginate(&wb, &grids);
        if pages.is_empty() {
            return Err("no sheets to show".into());
        }
        let (deck, slide) = text_deck().ok_or("no text context")?;
        Ok(Book { wb, grids, pages, drawings, deck, slide })
    }

    /// 한 쪽의 크기 (시트 픽셀)
    pub fn page_size(&self, index: usize) -> Option<(f32, f32)> {
        self.pages.get(index).map(|p| (p.w, p.h))
    }

    /// 한 쪽을 긴 변 px로 그린다: (가로, 세로, 미리 곱한 RGBA)
    pub fn render(&self, index: usize, px: f32) -> Option<(u32, u32, Vec<u8>)> {
        let page = self.pages.get(index)?;
        let s = px / page.w.max(page.h);
        let w = (page.w * s).round().clamp(1.0, u16::MAX as f32) as u16;
        let h = (page.h * s).round().clamp(1.0, u16::MAX as f32) as u16;
        let text = Texts { ctx: deckcraft_model::resolve::Ctx::for_slide(&self.deck, &self.slide)?, widths: HashMap::new() };
        let mut c = Canvas { ctx: RenderContext::new_with(w, h, RenderSettings { num_threads: 0, ..Default::default() }), s, text };
        self.draw(page, &mut c);
        c.ctx.flush();
        let mut pixels = vec![0u8; w as usize * h as usize * 4];
        c.ctx.render(PixmapMut::new(w, h, &mut pixels)?, &mut Resources::new());
        Some((w as u32, h as u32, pixels))
    }

    fn draw(&self, page: &Page, c: &mut Canvas) {
        let wb = &self.wb;
        let g = &self.grids[page.grid];
        let sh: &Sheet = &wb.sheets[g.si];
        let top = MARGIN + if page.label.is_some() { LABEL_H } else { 0.0 };
        if let Some(label) = &page.label {
            let font = TextFont { name: "맑은 고딕".into(), size: 14.0, bold: true, italic: false, underline: None, strike: false, color: [0x40; 3] };
            let l = c.text.layout(&[label.as_str()], &font, Rect::new(0.0, 0.0, WIDE, (LABEL_H - 8.0) as f64), Anchor::Middle, Align::Left, false);
            c.text_at(&l, Rect::new(0.0, 0.0, WIDE, (LABEL_H - 8.0) as f64), MARGIN, MARGIN, None);
        }
        let (nr, nc) = (page.rows.len(), page.cols.len());
        let x_of = |gi: usize| MARGIN + g.xs[gi] - g.xs[page.cols.start];
        let y_of = |gi: usize| top + g.ys[gi] - g.ys[page.rows.start];
        let at = |lr: usize, lc: usize| CellRef::new(g.rows[page.rows.start + lr], g.cols[page.cols.start + lc]);
        let (grid_l, grid_t, grid_r, grid_b) = (x_of(page.cols.start), y_of(page.rows.start), x_of(page.cols.end), y_of(page.rows.end));

        // 이 쪽에 걸친 병합: 칸 차례 범위와 함께
        let mut merges: Vec<(CellRef, Range<usize>, Range<usize>)> = Vec::new();
        let mut in_merge: Vec<Option<usize>> = vec![None; nr * nc];
        for m in &sh.merges {
            let r = g.rows.partition_point(|&r| r < m.start.row)..g.rows.partition_point(|&r| r <= m.end.row);
            let k = g.cols.partition_point(|&k| k < m.start.col)..g.cols.partition_point(|&k| k <= m.end.col);
            if r.is_empty() || k.is_empty() || r.end <= page.rows.start || r.start >= page.rows.end || k.end <= page.cols.start || k.start >= page.cols.end {
                continue;
            }
            for gr in r.start.max(page.rows.start)..r.end.min(page.rows.end) {
                for gc in k.start.max(page.cols.start)..k.end.min(page.cols.end) {
                    in_merge[(gr - page.rows.start) * nc + gc - page.cols.start] = Some(merges.len());
                }
            }
            merges.push((m.start, r, k));
        }

        let mut cf = CfCache::new();
        let looks: Vec<Look> = (0..nr * nc).map(|i| look(wb, g.si, sh, at(i / nc, i % nc), &mut cf)).collect();
        let merge_looks: Vec<Look> = merges.iter().map(|(a, ..)| look(wb, g.si, sh, *a, &mut cf)).collect();

        // 눈금선을 빼는 자리: 세로선은 행마다 경계 nc+1개, 가로선은 열마다 경계 nr+1개
        let mut skip_v = vec![false; nr * (nc + 1)];
        let mut skip_h = vec![false; (nr + 1) * nc];
        let local = |r: &Range<usize>, start: usize, len: usize| r.start.max(start) - start..r.end.min(start + len) - start;
        for (k, (_, r, cols)) in merges.iter().enumerate() {
            let (lr, lc) = (local(r, page.rows.start, nr), local(cols, page.cols.start, nc));
            let filled = merge_looks[k].fill.is_some();
            for row in lr.clone() {
                for b in lc.start..=lc.end {
                    if filled || (b > lc.start && b < lc.end) {
                        skip_v[row * (nc + 1) + b] = true;
                    }
                }
            }
            for b in lr.start..=lr.end {
                for col in lc.clone() {
                    if filled || (b > lr.start && b < lr.end) {
                        skip_h[b * nc + col] = true;
                    }
                }
            }
        }
        for lr in 0..nr {
            for lc in 0..nc {
                if in_merge[lr * nc + lc].is_none() && looks[lr * nc + lc].fill.is_some() {
                    skip_v[lr * (nc + 1) + lc] = true;
                    skip_v[lr * (nc + 1) + lc + 1] = true;
                    skip_h[lr * nc + lc] = true;
                    skip_h[(lr + 1) * nc + lc] = true;
                }
            }
        }

        // 칸 글자를 먼저 놓아 본다: 옆 빈칸으로 넘치는 글자 아래의 눈금선을 빼야 해서
        let mut jobs: Vec<TextJob> = Vec::new();
        let free = |lr: usize, lc: usize| in_merge[lr * nc + lc].is_none() && sh.value_ref(at(lr, lc)).is_none_or(|v| v.is_empty());
        for lr in 0..nr {
            for lc in 0..nc {
                if in_merge[lr * nc + lc].is_some() {
                    continue;
                }
                let (gr, gc) = (page.rows.start + lr, page.cols.start + lc);
                let cell = Rect::new(x_of(gc) as f64, y_of(gr) as f64, x_of(gc + 1) as f64, y_of(gr + 1) as f64);
                let look = &looks[lr * nc + lc];
                // 가운데 맞춤(선택 영역)은 오른쪽의 같은 맞춤 빈칸들까지 함께 쓴다
                let mut across = 0.0;
                if look.style.align.h == HAlign::CenterAcross {
                    let mut k = lc + 1;
                    while k < nc && free(lr, k) && looks[lr * nc + k].style.align.h == HAlign::CenterAcross {
                        across += x_of(page.cols.start + k + 1) - x_of(page.cols.start + k);
                        k += 1;
                    }
                }
                let Some(mut job) = cell_text(wb, sh, &mut c.text, at(lr, lc), look, cell, across, false) else { continue };
                if let Some(need) = job.overflow {
                    // 넘치는 글자는 빈 옆칸으로 이어 쓴다 (오른쪽 맞춤은 왼쪽으로, 가운데는 양쪽으로)
                    let (want_l, want_r) = match job.align {
                        HAlign::Right => (need, 0.0),
                        HAlign::Center => (need / 2.0, need / 2.0),
                        _ => (0.0, need),
                    };
                    let (mut l, mut r) = (lc, lc);
                    let (mut got_l, mut got_r) = (0.0, 0.0);
                    while got_l < want_l && l > 0 && free(lr, l - 1) {
                        l -= 1;
                        got_l += x_of(page.cols.start + l + 1) - x_of(page.cols.start + l);
                    }
                    while got_r < want_r && r + 1 < nc && free(lr, r + 1) {
                        r += 1;
                        got_r += x_of(page.cols.start + r + 1) - x_of(page.cols.start + r);
                    }
                    for b in l + 1..=r {
                        skip_v[lr * (nc + 1) + b] = true;
                    }
                    job.span = (cell.x0 - got_l as f64, cell.x1 + got_r as f64);
                }
                jobs.push(job);
            }
        }
        for (k, (anchor, r, cols)) in merges.iter().enumerate() {
            let cell = Rect::new(x_of(cols.start) as f64, y_of(r.start) as f64, x_of(cols.end) as f64, y_of(r.end) as f64);
            jobs.extend(cell_text(wb, sh, &mut c.text, *anchor, &merge_looks[k], cell, 0.0, true));
        }

        // 쪽에 담은 칸 밖으로 나가는 병합·글자는 자른다
        c.push_clip(grid_l, grid_t, grid_r, grid_b);
        if sh.show_gridlines {
            for b in 0..=nc {
                c.runs(nr, |i| !skip_v[i * (nc + 1) + b], |i| y_of(page.rows.start + i), true, x_of(page.cols.start + b));
            }
            for b in 0..=nr {
                c.runs(nc, |i| !skip_h[b * nc + i], |i| x_of(page.cols.start + i), false, y_of(page.rows.start + b));
            }
        }
        for lr in 0..nr {
            for lc in 0..nc {
                if in_merge[lr * nc + lc].is_none()
                    && let Some(rgb) = looks[lr * nc + lc].fill
                {
                    let (gr, gc) = (page.rows.start + lr, page.cols.start + lc);
                    c.fill(x_of(gc), y_of(gr), x_of(gc + 1), y_of(gr + 1), rgb);
                }
            }
        }
        for (k, (_, r, cols)) in merges.iter().enumerate() {
            if let Some(rgb) = merge_looks[k].fill {
                c.fill(x_of(cols.start), y_of(r.start), x_of(cols.end), y_of(r.end), rgb);
            }
        }
        for job in &jobs {
            let clip = job.needs_clip().then_some((job.span.0 as f32, job.cell.y0 as f32, job.span.1 as f32, job.cell.y1 as f32));
            c.text_at(&job.layout, job.rect, job.x, job.cell.y0 as f32, clip);
        }

        // 테두리: 칸마다 오른쪽·아래는 늘, 왼쪽·위는 옆 칸이 그 자리에 선을 두지 않았을 때만 (같은 선을 두 번 칠하지 않게)
        let same_merge = |a: usize, b: usize| in_merge[a].is_some() && in_merge[a] == in_merge[b];
        for lr in 0..nr {
            for lc in 0..nc {
                let i = lr * nc + lc;
                let (gr, gc) = (page.rows.start + lr, page.cols.start + lc);
                let (x0, y0, x1, y1) = (x_of(gc), y_of(gr), x_of(gc + 1), y_of(gr + 1));
                let b = &looks[i].style.borders;
                if !b.left.is_none() && (lc == 0 || (looks[i - 1].style.borders.right.is_none() && !same_merge(i, i - 1))) {
                    c.border(wb, b.left, false, x0, y0, y1);
                }
                if !b.top.is_none() && (lr == 0 || (looks[i - nc].style.borders.bottom.is_none() && !same_merge(i, i - nc))) {
                    c.border(wb, b.top, true, y0, x0, x1);
                }
                if !b.right.is_none() && (lc + 1 == nc || !same_merge(i, i + 1)) {
                    c.border(wb, b.right, false, x1, y0, y1);
                }
                if !b.bottom.is_none() && (lr + 1 == nr || !same_merge(i, i + nc)) {
                    c.border(wb, b.bottom, true, y1, x0, x1);
                }
                if in_merge[i].is_none() {
                    c.diagonals(wb, b, (x0, y0, x1, y1));
                }
            }
        }
        for (k, (_, r, cols)) in merges.iter().enumerate() {
            c.diagonals(wb, &merge_looks[k].style.borders, (x_of(cols.start), y_of(r.start), x_of(cols.end), y_of(r.end)));
        }
        c.pop_clip();
    }
}

/// 엑셀은 높이를 정하지 않은 행을 그 행의 가장 큰 글꼴(줄 바꿈 글은 줄 수)에 맞춰 연다. gridcraft가 파일을 열 때처럼 맞추되,
/// 파일이 더 높게 적어 둔 행은 그대로 둔다 (gridcraft의 어림이 엑셀보다 작을 수 있다)
fn fit_rows(wb: &mut Workbook, si: usize) {
    let mut rows: Vec<u32> = wb.sheets[si].cells.iter().map(|(c, _)| c.row).collect();
    rows.sort_unstable();
    rows.dedup();
    rows.truncate(MAX_ROWS * 2);
    for row in rows {
        let before = wb.sheets[si].rows.get(&row).and_then(|i| i.size);
        gridcraft_engine::cmd::auto_row_height(wb, si, row);
        let after = wb.sheets[si].rows.get(&row).and_then(|i| i.size);
        if let Some(before) = before
            && after.is_none_or(|a| before > a + 0.5)
            && let Some(sh) = wb.sheet_mut(si)
        {
            sh.rows.entry(row).or_default().size = Some(before);
        }
    }
}

/// 시트에서 그릴 행·열을 고른다: 쓰인 범위(A1 가까이면 A1부터)와 걸친 병합, 그리고 좁거나 짧으면 빈 줄을 더 붙인다.
/// 쓰인 칸이 없으면 None (blank이면 빈 눈금)
fn grid(sh: &Sheet, si: usize, blank: bool) -> Option<Grid> {
    let used = match sh.used_range() {
        Some(r) => r,
        None if blank => gridcraft_engine::core::RangeRef::cell(CellRef::new(0, 0)),
        None => return None,
    };
    let r0 = if used.start.row < 50 { 0 } else { used.start.row };
    let c0 = if used.start.col < 10 { 0 } else { used.start.col };
    let (mut r1, mut c1) = (used.end.row, used.end.col);
    for m in &sh.merges {
        if m.start.row <= r1 && m.end.row >= r0 && m.start.col <= c1 && m.end.col >= c0 {
            r1 = r1.max(m.end.row);
            c1 = c1.max(m.end.col);
        }
    }
    let (rows, ys) = lines(r0, r1, MIN_H, MAX_ROWS, gridcraft_engine::core::MAX_ROWS, |r| (!sh.is_row_hidden(r)).then(|| sh.row_height(r)));
    let (cols, xs) = lines(c0, c1, MIN_W, MAX_COLS, gridcraft_engine::core::MAX_COLS, |k| (!sh.is_col_hidden(k)).then(|| sh.col_width(k)));
    (!rows.is_empty() && !cols.is_empty()).then_some(Grid { si, rows, ys, cols, xs })
}

/// first..=last 가운데 보이는 줄과 쌓은 위치. 다 쌓아도 min보다 짧으면 뒤의 빈 줄을 더 붙인다 (많아야 100줄)
fn lines(first: u32, last: u32, min: f32, max_n: usize, limit: u32, size: impl Fn(u32) -> Option<f32>) -> (Vec<u32>, Vec<f32>) {
    let mut ids = Vec::new();
    let mut pos = vec![0.0f32];
    let mut i = first;
    while i < limit && ids.len() < max_n && (i <= last || (pos[pos.len() - 1] < min && i <= last.saturating_add(100))) {
        if let Some(s) = size(i).filter(|s| *s > 0.0) {
            ids.push(i);
            pos.push(pos[pos.len() - 1] + s);
        }
        i += 1;
    }
    (ids, pos)
}

/// 시트들을 쪽으로 자른다: 열 묶음마다 위에서 아래로
fn paginate(wb: &Workbook, grids: &[Grid]) -> Vec<Page> {
    let labels = grids.len() > 1;
    let mut pages = Vec::new();
    for (gi, g) in grids.iter().enumerate() {
        let sh = &wb.sheets[g.si];
        let sizes = |p: &[f32]| p.windows(2).map(|w| w[1] - w[0]).collect::<Vec<f32>>();
        // 열 묶음은 고르게 나눈다 (조금 넘쳤다고 끝 묶음이 열 한두 개짜리 쪽이 되지 않게).
        // 병합을 가르는 자리에서는 끊지 않고 병합 앞에서 끊는다
        let total = g.xs[g.xs.len() - 1];
        let even = total / (total / MAX_W).ceil().max(1.0);
        let bands = split(&sizes(&g.xs), even, MAX_W, |i| {
            let (a, b) = (g.cols[i - 1], g.cols[i]);
            sh.merges.iter().filter(|m| m.start.col <= a && m.end.col >= b).map(|m| g.cols.partition_point(|&k| k < m.start.col)).min()
        });
        let chunks = split(&sizes(&g.ys), MAX_H, MAX_H, |i| {
            let (a, b) = (g.rows[i - 1], g.rows[i]);
            sh.merges.iter().filter(|m| m.start.row <= a && m.end.row >= b).map(|m| g.rows.partition_point(|&r| r < m.start.row)).min()
        });
        let w = bands.iter().map(|b| g.xs[b.end] - g.xs[b.start]).fold(MIN_W, f32::max) + 2.0 * MARGIN;
        for (bi, band) in bands.iter().enumerate() {
            for (ci, rows) in chunks.iter().enumerate() {
                if pages.len() >= MAX_PAGES {
                    return pages;
                }
                let label = (labels && ci == 0).then(|| if bi == 0 { sh.name.clone() } else { format!("{} (계속)", sh.name) });
                let h = 2.0 * MARGIN + if label.is_some() { LABEL_H } else { 0.0 } + g.ys[rows.end] - g.ys[rows.start];
                pages.push(Page { grid: gi, rows: rows.clone(), cols: band.clone(), label, w, h });
            }
        }
    }
    pages
}

/// 줄 크기들을 묶음으로 나눈다: 묶음마다 target에 닿을 때까지 담되 limit은 넘지 않는다 (한 줄이 limit보다 크면 그 줄만).
/// `merge_start(i)`: i번째 줄 앞에서 끊으면 가르게 되는 병합의 첫 줄
fn split(sizes: &[f32], target: f32, limit: f32, merge_start: impl Fn(usize) -> Option<usize>) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut a = 0;
    while a < sizes.len() {
        let (mut b, mut sum) = (a, 0.0);
        while b < sizes.len() && (b == a || (sum < target && sum + sizes[b] <= limit)) {
            sum += sizes[b];
            b += 1;
        }
        // 끊는 자리가 병합을 가르면 그 병합 앞으로 당긴다. 당긴 자리가 다른 병합을 가를 수 있어 가르지 않을 때까지 되풀이
        while b < sizes.len()
            && let Some(s) = merge_start(b)
        {
            if s > a {
                b = s;
                continue;
            }
            // 병합이 이 묶음 첫 줄부터 걸쳐 있다: 상한 안에 들면 병합이 끝나는 데까지 늘린다 (못 들면 가를 수밖에)
            let (mut e, mut w) = (b, sizes[a..b].iter().sum::<f32>());
            while e < sizes.len() && merge_start(e).is_some() && w + sizes[e] <= limit {
                w += sizes[e];
                e += 1;
            }
            if e == sizes.len() || merge_start(e).is_none() {
                b = e;
            }
            break;
        }
        out.push(a..b);
        a = b;
    }
    out
}

/// 칸이 보이는 모양: 칸 서식에 표 스타일과 조건부 서식을 얹은 것 (gridcraft 인쇄와 같은 차례)
struct Look {
    style: Style,
    fill: Option<[u8; 3]>,
    cf: Option<CfLook>,
}

fn look(wb: &Workbook, si: usize, sh: &Sheet, c: CellRef, cf: &mut CfCache) -> Look {
    let mut style = match sh.table_at(c) {
        Some(t) => gridcraft_engine::tables::table_cell_shown_style(wb, si, t, cf.table_edges(sh, t), c),
        None => wb.styles.get(sh.style_id(c)).clone(),
    };
    let cfl = cf.look(wb, si, c);
    if let Some(st) = cfl.as_ref().and_then(|l| l.style.as_ref()) {
        if st.fill.pattern != PatternType::None {
            style.fill = st.fill;
        }
        if st.font.color != Color::Auto {
            style.font.color = st.font.color;
        }
        style.font.bold |= st.font.bold;
        style.font.italic |= st.font.italic;
        style.font.strike |= st.font.strike;
        if st.font.underline != Underline::None {
            style.font.underline = st.font.underline;
        }
        // 조건부 서식에서 General은 "정하지 않음"이다
        if st.num_fmt.as_str() != "General" {
            style.num_fmt = st.num_fmt.clone();
        }
        for (dst, src) in [
            (&mut style.borders.left, st.borders.left),
            (&mut style.borders.right, st.borders.right),
            (&mut style.borders.top, st.borders.top),
            (&mut style.borders.bottom, st.borders.bottom),
        ] {
            if !src.is_none() {
                *dst = src;
            }
        }
    }
    let mut fill = match style.fill.pattern {
        PatternType::None => None,
        PatternType::Solid => style.fill.fg.resolve(&wb.theme),
        // 무늬 채우기는 앞·뒤 색을 섞은 한 색으로
        _ => {
            let fg = style.fill.fg.resolve(&wb.theme).unwrap_or([0, 0, 0]);
            let bg = style.fill.bg.resolve(&wb.theme).unwrap_or([255, 255, 255]);
            Some([0, 1, 2].map(|i| ((fg[i] as u16 + bg[i] as u16 * 3) / 4) as u8))
        }
    };
    if let Some(rgb) = cfl.as_ref().and_then(|l| l.scale_fill) {
        fill = Some(rgb);
    }
    Look { style, fill, cf: cfl }
}

/// 칸 글자 하나: 놓은 글자와 그릴 자리
struct TextJob {
    layout: TextLayout,
    /// 글자를 놓은 상자 (layout 기준)와 그 상자의 왼쪽이 갈 x
    rect: Rect,
    x: f32,
    /// 칸 (병합이면 병합 전체)
    cell: Rect,
    /// 글자가 써도 되는 가로 범위 (넘쳐 쓰면 옆칸까지)
    span: (f64, f64),
    /// 칸보다 넓어 옆으로 넘쳐야 하는 폭
    overflow: Option<f32>,
    align: HAlign,
}

impl TextJob {
    fn needs_clip(&self) -> bool {
        let x0 = self.x as f64 + self.rect.x0;
        // 세로는 줄 높이가 칸을 넘을 때만 (글꼴의 줄 높이는 글자보다 조금 커서, 꼭 맞는 행에서도 안쪽 여백을 넘는다)
        x0 < self.span.0 - 0.5 || x0 + self.layout.content_width > self.span.1 + 0.5 || self.layout.content_height > self.cell.height() + 2.0
    }
}

/// 칸 c의 글자를 놓는다 (gridcraft 인쇄의 칸 글자와 같은 규칙: 표시 형식, 맞춤, 줄 바꿈, 축소, 숫자가 넘치면 #)
#[allow(clippy::too_many_arguments)]
fn cell_text(wb: &Workbook, sh: &Sheet, text: &mut Texts, c: CellRef, look: &Look, cell: Rect, across: f32, merged: bool) -> Option<TextJob> {
    let v = sh.value(c);
    if v.is_empty() || look.cf.as_ref().is_some_and(|cf| cf.hide_value) || (!sh.show_zeros && v.as_f64() == Some(0.0)) {
        return None;
    }
    let st = &look.style;
    let (w, h) = (cell.width() as f32, cell.height() as f32);
    let indent = st.align.indent as f32 * INDENT;
    let avail = (w - 2.0 * PAD - indent).max(0.0);
    let code = st.num_fmt.as_str();
    let formatted = gridcraft_engine::display::format(&v, code, wb);
    let mut color = formatted.color.and_then(gridcraft_engine::numfmt::FormatColor::rgb).or_else(|| st.font.color.resolve(&wb.theme)).unwrap_or([0, 0, 0]);
    if look.cf.as_ref().and_then(|x| x.style.as_ref()).is_some_and(|s| s.font.color != Color::Auto) {
        color = st.font.color.resolve(&wb.theme).unwrap_or(color);
    }
    let mut font = TextFont {
        name: if st.font.name.is_empty() { "Calibri".into() } else { st.font.name.clone() },
        size: st.font.size.clamp(1.0, 409.0) as f64 * 96.0 / 72.0,
        bold: st.font.bold,
        italic: st.font.italic,
        underline: match st.font.underline {
            Underline::None => None,
            Underline::Double | Underline::DoubleAccounting => Some("dbl"),
            _ => Some("sng"),
        },
        strike: st.font.strike,
        color,
    };
    let is_num = matches!(v, Value::Number(_));
    let wrap = st.align.wrap;
    let mut s = if code == "General"
        && let Value::Number(n) = v
    {
        let digit = text.width(&font, '0').max(0.1);
        let fit = ((avail as f64 / digit).floor().max(1.0) as usize).min(11);
        gridcraft_engine::numfmt::format_general_fit(n, fit).unwrap_or_else(|| "#".repeat(fit))
    } else {
        gridcraft_engine::display::value_text_as(wb, &v, code)
    };
    if !wrap {
        s = s.replace(['\r', '\n'], " ");
    }
    if s.is_empty() {
        return None;
    }
    let align = text_align(st.align.h, &v);
    let anchor = match st.align.v {
        VAlign::Top => Anchor::Top,
        VAlign::Bottom => Anchor::Bottom,
        _ => Anchor::Middle,
    };
    if wrap {
        // 칸 폭에서 줄을 바꾸고 단락 맞춤으로 놓는다
        let rect = Rect::new(0.0, 0.0, avail.max(1.0) as f64, h as f64);
        let paras: Vec<&str> = s.split('\n').map(|p| p.trim_end_matches('\r')).collect();
        let deck_align = match align {
            HAlign::Right => Align::Right,
            HAlign::Center => Align::Center,
            _ => Align::Left,
        };
        let layout = text.layout(&paras, &font, rect, anchor, deck_align, true);
        let x = cell.x0 as f32 + PAD + if align == HAlign::Right { 0.0 } else { indent };
        return Some(TextJob { layout, rect, x, cell, span: (cell.x0, cell.x1), overflow: None, align });
    }
    let rect = Rect::new(0.0, 0.0, WIDE, h as f64);
    let mut layout = text.layout(&[s.as_str()], &font, rect, anchor, Align::Left, false);
    let mut tw = layout.content_width as f32;
    if st.align.shrink && tw > avail && tw > 0.0 {
        font.size = (font.size * (avail / tw) as f64).max(1.0);
        layout = text.layout(&[s.as_str()], &font, rect, anchor, Align::Left, false);
        tw = layout.content_width as f32;
    }
    if is_num && tw > avail + 0.01 {
        let hash = text.width(&font, '#').max(0.1);
        let n = ((avail as f64 / hash).floor().max(1.0) as usize).min(255);
        let hashes = "#".repeat(n);
        layout = text.layout(&[hashes.as_str()], &font, rect, anchor, Align::Left, false);
        tw = layout.content_width as f32;
    }
    let x = match align {
        HAlign::Right => cell.x1 as f32 - PAD - tw - indent,
        HAlign::Center => cell.x0 as f32 + (w + across - tw) / 2.0,
        _ => cell.x0 as f32 + PAD + indent,
    };
    let need = tw + 2.0 * PAD + indent - w;
    let overflow = (!merged && !is_num && across <= 0.0 && need > 0.0).then_some(need);
    Some(TextJob { layout, rect, x, cell, span: (cell.x0, cell.x1 + across as f64), overflow, align })
}

/// 일반 맞춤은 숫자는 오른쪽, 참·거짓과 오류는 가운데, 글은 왼쪽
fn text_align(h: HAlign, v: &Value) -> HAlign {
    match h {
        HAlign::General => match v {
            Value::Number(_) => HAlign::Right,
            Value::Bool(_) | Value::Error(_) => HAlign::Center,
            _ => HAlign::Left,
        },
        HAlign::CenterAcross | HAlign::Distributed => HAlign::Center,
        HAlign::Justify | HAlign::Fill => HAlign::Left,
        other => other,
    }
}

struct TextFont {
    name: String,
    /// 픽셀
    size: f64,
    bold: bool,
    italic: bool,
    underline: Option<&'static str>,
    strike: bool,
    color: [u8; 3],
}

/// deckcraft 글자 배치 (표 칸 글자와 같은 방식). 글자 폭은 글꼴별로 기억해 둔다
struct Texts<'a> {
    ctx: deckcraft_model::resolve::Ctx<'a>,
    widths: HashMap<(String, u64, bool, bool, char), f64>,
}

impl Texts<'_> {
    fn layout(&self, paras: &[&str], f: &TextFont, rect: Rect, anchor: Anchor, align: Align, wrap: bool) -> TextLayout {
        let [r, g, b] = f.color;
        let props = RunProps {
            font: Some(f.name.clone()),
            font_ea: Some(f.name.clone()),
            font_cs: Some(f.name.clone()),
            size: Some(f.size),
            bold: Some(f.bold),
            italic: Some(f.italic),
            underline: f.underline.map(str::to_string),
            strike: f.strike.then_some(Strike::Single),
            fill: Some(TextFill::Solid { color: ColorRef::rgb(Rgba::rgb(r, g, b)) }),
            ..Default::default()
        };
        let paragraphs = paras
            .iter()
            .map(|t| Paragraph {
                props: ParaProps { align: Some(align), ..Default::default() },
                runs: if t.is_empty() { vec![] } else { vec![Run { text: t.to_string(), props: props.clone(), kind: RunKind::Text }] },
                end_props: props.clone(),
                ..Default::default()
            })
            .collect();
        let body = TextBody {
            body: BodyProps {
                inset_l: Some(0.0),
                inset_r: Some(0.0),
                inset_t: Some(PAD as f64),
                inset_b: Some(PAD as f64),
                anchor: Some(anchor),
                wrap: Some(wrap),
                autofit: Some(AutoFit::None),
                ..Default::default()
            },
            paragraphs,
            ..Default::default()
        };
        let shape = Shape::table_cell(body.clone());
        deckcraft_text::layout(&self.ctx, &shape, &body, &Opts { rect, fields: &NoFields, prompt_color: None, no_shrink: true })
    }

    fn width(&mut self, f: &TextFont, ch: char) -> f64 {
        let key = (f.name.clone(), f.size.to_bits(), f.bold, f.italic, ch);
        if let Some(w) = self.widths.get(&key) {
            return *w;
        }
        let one = ch.to_string();
        let w = self.layout(&[one.as_str()], f, Rect::new(0.0, 0.0, WIDE, 100.0), Anchor::Top, Align::Left, false).content_width;
        self.widths.insert(key, w);
        w
    }
}

/// 그림판: 바탕과 선은 장치 픽셀에 맞춘 사각형으로, 글자는 deckcraft로
struct Canvas<'a> {
    ctx: RenderContext,
    /// 시트 픽셀 → 장치 픽셀
    s: f32,
    text: Texts<'a>,
}

impl Canvas<'_> {
    fn dev(&self, v: f32) -> f64 {
        (v * self.s).round() as f64
    }

    fn paint(&mut self, [r, g, b]: [u8; 3]) {
        self.ctx.set_transform(Affine::IDENTITY);
        self.ctx.set_paint(Paint::from_rgb8(r, g, b));
    }

    /// 장치 픽셀 사각형
    fn rect_dev(&mut self, x0: f64, y0: f64, x1: f64, y1: f64) {
        if x1 > x0 && y1 > y0 {
            self.ctx.fill_rect(&Rect::new(x0, y0, x1, y1));
        }
    }

    fn fill(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, rgb: [u8; 3]) {
        self.paint(rgb);
        let (a, b, c, d) = (self.dev(x0), self.dev(y0), self.dev(x1), self.dev(y1));
        self.rect_dev(a, b, c, d);
    }

    fn push_clip(&mut self, x0: f32, y0: f32, x1: f32, y1: f32) {
        self.ctx.set_transform(Affine::IDENTITY);
        let r = Rect::new(self.dev(x0), self.dev(y0), self.dev(x1), self.dev(y1));
        self.ctx.push_clip_layer(&r.to_path(0.1));
    }

    fn pop_clip(&mut self) {
        self.ctx.pop_layer();
    }

    /// 한 경계(vertical이면 x=at, 아니면 y=at)를 따라 끊기지 않고 이어지는 칸들의 눈금선을 한 번에 칠한다.
    /// `keep(i)`: i번째 칸 옆의 선을 그리는가, `pos(i)`: i번째 칸이 시작하는 자리
    fn runs(&mut self, n: usize, keep: impl Fn(usize) -> bool, pos: impl Fn(usize) -> f32, vertical: bool, at: f32) {
        self.paint(GRID);
        let mut i = 0;
        while i < n {
            if !keep(i) {
                i += 1;
                continue;
            }
            let start = i;
            while i < n && keep(i) {
                i += 1;
            }
            let (at, a, b) = (self.dev(at), self.dev(pos(start)), self.dev(pos(i)));
            if vertical {
                self.rect_dev(at, a, at + 1.0, b + 1.0);
            } else {
                self.rect_dev(a, at, b + 1.0, at + 1.0);
            }
        }
    }

    /// 칸 경계 하나의 테두리. horizontal이면 y=at, from..to는 x
    fn border(&mut self, wb: &Workbook, line: BorderLine, horizontal: bool, at: f32, from: f32, to: f32) {
        let rgb = line.color.resolve(&wb.theme).unwrap_or([0, 0, 0]);
        // (굵기, 켜고 끄는 길이) 시트 픽셀
        let (width, dash): (f32, &[f32]) = match line.style {
            BorderStyle::None => return,
            BorderStyle::Thin => (1.0, &[]),
            BorderStyle::Hair => (1.0, &[1.0, 1.0]),
            BorderStyle::Dotted => (1.0, &[1.0, 2.0]),
            BorderStyle::Dashed => (1.0, &[4.0, 2.0]),
            BorderStyle::DashDot => (1.0, &[6.0, 2.0, 2.0, 2.0]),
            BorderStyle::DashDotDot => (1.0, &[6.0, 2.0, 2.0, 2.0, 2.0, 2.0]),
            BorderStyle::Medium => (2.0, &[]),
            BorderStyle::MediumDashed => (2.0, &[6.0, 3.0]),
            BorderStyle::MediumDashDot => (2.0, &[8.0, 3.0, 3.0, 3.0]),
            BorderStyle::MediumDashDotDot => (2.0, &[8.0, 3.0, 3.0, 3.0, 3.0, 3.0]),
            BorderStyle::SlantDashDot => (2.0, &[8.0, 2.0, 3.0, 2.0]),
            BorderStyle::Thick => (3.0, &[]),
            BorderStyle::Double => (1.0, &[]),
        };
        self.paint(rgb);
        let wd = (width * self.s).round().max(1.0) as f64;
        let offsets: &[f32] = if line.style == BorderStyle::Double { &[-1.0, 1.0] } else { &[0.0] };
        for off in offsets {
            let c = self.dev(at + off) - (wd / 2.0).floor();
            // 모서리가 비지 않게 양 끝을 굵기의 반만큼 늘인다
            let (a, b) = (self.dev(from) - (wd / 2.0).floor(), self.dev(to) + (wd / 2.0).ceil());
            let mut segs = vec![(a, b)];
            if !dash.is_empty() {
                segs.clear();
                let (mut p, mut k) = (a, 0);
                while p < b {
                    let len = (dash[k % dash.len()] * self.s).round().max(1.0) as f64;
                    if k % 2 == 0 {
                        segs.push((p, (p + len).min(b)));
                    }
                    p += len;
                    k += 1;
                }
            }
            for (s0, s1) in segs {
                if horizontal {
                    self.rect_dev(s0, c, s1, c + wd);
                } else {
                    self.rect_dev(c, s0, c + wd, s1);
                }
            }
        }
    }

    fn diagonals(&mut self, wb: &Workbook, b: &gridcraft_engine::model::Borders, (x0, y0, x1, y1): (f32, f32, f32, f32)) {
        for (line, from, to) in [(b.diag_down, (x0, y0), (x1, y1)), (b.diag_up, (x0, y1), (x1, y0))] {
            if line.is_none() {
                continue;
            }
            self.paint(line.color.resolve(&wb.theme).unwrap_or([0, 0, 0]));
            let w = if matches!(line.style, BorderStyle::Medium | BorderStyle::Thick) { 2.0 } else { 1.0 };
            self.ctx.set_stroke(Stroke::new((w * self.s).max(1.0) as f64));
            let mut p = BezPath::new();
            p.move_to(((from.0 * self.s) as f64, (from.1 * self.s) as f64));
            p.line_to(((to.0 * self.s) as f64, (to.1 * self.s) as f64));
            self.ctx.stroke_path(&p);
        }
    }

    /// 놓은 글자를 (x, y)에 그린다. clip이 있으면 그 안에서만
    fn text_at(&mut self, l: &TextLayout, rect: Rect, x: f32, y: f32, clip: Option<(f32, f32, f32, f32)>) {
        if let Some((x0, y0, x1, y1)) = clip {
            self.push_clip(x0, y0, x1, y1);
        }
        let m = Affine::scale(self.s as f64) * Affine::translate((x as f64, y as f64));
        deckcraft_render::draw_layout(&mut self.ctx, l, rect, m);
        if clip.is_some() {
            self.pop_clip();
        }
    }
}

/// 글자 배치에 쓰는 빈 발표 자료와 슬라이드 한 장
fn text_deck() -> Option<(deckcraft_model::Presentation, deckcraft_model::Slide)> {
    use deckcraft_model::defaults::{blank_presentation, layout_of_kind, new_slide};
    let mut p = blank_presentation(deckcraft_model::Size::new(960.0, 540.0), deckcraft_model::Theme::default(), false);
    let layout = layout_of_kind(&p, deckcraft_model::LayoutType::Blank)?;
    let slide = new_slide(&mut p, layout)?;
    Some((p, slide))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_lines_without_cutting_merges() {
        let sizes = [400.0; 10];
        // 1000에 두 줄씩
        assert_eq!(split(&sizes, 1000.0, 1000.0, |_| None), vec![0..2, 2..4, 4..6, 6..8, 8..10]);
        // 4번째 줄 앞에서 끊으면 3번째 줄부터의 병합을 가른다: 그 앞에서 끊는다
        assert_eq!(split(&sizes, 1000.0, 1000.0, |i| (i == 4).then_some(3))[..3], [0..2, 2..3, 3..5]);
        // 한 줄이 상한보다 커도 한 묶음으로
        assert_eq!(split(&[3000.0, 10.0], 1000.0, 1000.0, |_| None), vec![0..1, 1..2]);
        // 1920을 1800 안에서 나누면 960씩 둘 (1800 + 120이 아니라)
        assert_eq!(split(&[64.0; 30], 960.0, 1800.0, |_| None), vec![0..15, 15..30]);
        // 첫 줄부터의 병합(A:Q, 17줄 1088)이 목표를 넘어도 상한 안이면 병합 끝까지 한 묶음
        assert_eq!(split(&[64.0; 30], 960.0, 1800.0, |i| (i < 17).then_some(0)), vec![0..17, 17..30]);
        // 겹치는 병합 B:D와 C:E: C 앞으로 당기면 B:D를 가르니 B 앞까지 당기고, 다음 묶음은 B:E
        let merges = [(1, 3), (2, 4)];
        let start = |i: usize| merges.iter().filter(|&&(s, e)| s < i && e >= i).map(|&(s, _)| s).min();
        assert_eq!(split(&[400.0; 8], 1600.0, 1800.0, start), vec![0..1, 1..5, 5..8]);
        // 상한보다 넓은 병합은 가를 수밖에
        assert_eq!(split(&[64.0; 40], 960.0, 1800.0, |i| (i < 35).then_some(0))[0], 0..15);
    }

    #[test]
    fn general_alignment_follows_the_value() {
        assert_eq!(text_align(HAlign::General, &Value::Number(1.0)), HAlign::Right);
        assert_eq!(text_align(HAlign::General, &Value::Bool(true)), HAlign::Center);
        assert_eq!(text_align(HAlign::General, &Value::Text("가".into())), HAlign::Left);
        assert_eq!(text_align(HAlign::CenterAcross, &Value::Text("가".into())), HAlign::Center);
    }

    #[test]
    fn short_sheets_get_blank_lines_up_to_the_minimum() {
        let (ids, pos) = lines(0, 2, 100.0, 50, 1000, |_| Some(20.0));
        assert_eq!(ids, (0..5).collect::<Vec<_>>());
        assert_eq!(pos.last(), Some(&100.0));
        // 숨은 줄은 빼고
        let (ids, _) = lines(0, 3, 0.0, 50, 1000, |i| (i != 1).then_some(20.0));
        assert_eq!(ids, vec![0, 2, 3]);
    }
}
