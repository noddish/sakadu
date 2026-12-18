//! Windows와 맥 시제품의 오른쪽 미리 보기 창. 바깥 자리는 각 창의 사이드바·작업 막대에 맞춰 정한다.

use crate::draw::R;

pub const HEAD_H: f32 = 56.0;
const BTN: f32 = 28.0;
/// 기본 앱으로 열기
pub const G_OPEN: u16 = 0xE8A7;
/// 정보 화면의 아이콘 크기
pub const INFO_IMG: f32 = 128.0;
/// 확장자로 종류를 알 수 없을 때 글인지 읽어 볼 최대 크기
pub const SNIFF_MAX: u64 = 2 * 1024 * 1024;
pub const PANE_LINES: usize = 600;

pub fn width(window: f32) -> f32 {
    340.0_f32.min(window * 0.4)
}

/// 머리의 단추 (고정, 기본 앱으로 열기)
pub fn head_buttons(pr: R) -> (R, R) {
    let t = pr.t + (HEAD_H - BTN) / 2.0;
    let open = R::new(pr.r - 12.0 - BTN, t, pr.r - 12.0, t + BTN);
    let pin = R::new(open.l - 4.0 - BTN, open.t, open.l - 4.0, open.b);
    (pin, open)
}

/// 머리의 글자 자리 (이름, 그 아래 종류·크기)
pub fn head_text(pr: R) -> (R, R) {
    let (pin, _) = head_buttons(pr);
    let (l, r) = (pr.l + 40.0, pin.l - 8.0);
    (R::new(l, pr.t + 10.0, r, pr.t + 30.0), R::new(l, pr.t + 30.0, r, pr.t + 46.0))
}

pub fn body(pr: R) -> R {
    let t = pr.t + HEAD_H;
    R::new(pr.l + 16.0, t, pr.r - 16.0, (pr.b - 16.0).max(t + 40.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_fits_a_narrow_window_and_leaves_room_for_buttons() {
        assert_eq!((width(700.0), width(1200.0)), (280.0, 340.0));
        let pane = R::new(100.0, 20.0, 380.0, 320.0);
        let (pin, open) = head_buttons(pane);
        let (name, detail) = head_text(pane);
        assert_eq!((pin.l, open.l, open.t), (308.0, 340.0, 34.0));
        assert_eq!((name.r, detail.r, detail.b), (300.0, 300.0, 66.0));
        assert_eq!(body(pane), R::new(116.0, 76.0, 364.0, 304.0));
    }
}
