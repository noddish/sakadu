//! 새 버전 알림: 도구 막대의 칩과 설정 › 정보의 줄. 묻고 받고 바꾸는 일은 crate::updater가 뒤 스레드에서 한다.
//!
//! 켜고 나서 잠시 뒤와 10분마다, 창에 돌아왔을 때 확인해, 새 버전이 있으면 칩을 띄운다. 누르면 받아서 바꿔 넣고 새 버전으로 다시 켠다
//! (화면은 세션에서 돌아온다). ×를 누르면 하루 동안 알리지 않는다

use super::*;
use crate::updater::{self, Offer};
use sakadu::ui::toolbar::{ChipHover, UpdateChip, paint_update_chip, update_chip};
use sakadu::update::{self, ByHand, Prefs, Stage, Trouble};
use std::path::PathBuf;
use std::time::Instant;

/// 다음 확인까지, 또는 다시 켤 수 있을 때까지
pub(super) const TIMER_UPDATE: usize = 57;

/// 뒤 스레드가 보내는 것
pub(super) enum UpdateMsg {
    /// 확인이 끝났다. by_hand: 설정의 '지금 확인'으로 물은 것
    Checked { found: std::result::Result<Option<Offer>, String>, by_hand: bool },
    /// 받는 중 (0~100)
    Got(u8),
    /// 다 받아 임시 폴더에 풀었다
    Fetched(std::result::Result<PathBuf, Trouble>),
    /// 바꿔 넣었다. 다시 띄울 파일
    Installed(std::result::Result<PathBuf, Trouble>),
}

pub(super) struct UpdateState {
    /// 확인하고 알리기를 켜 두었는지 (설정이 그릴 때마다 파일을 읽지 않게 들고 있는다)
    pub(super) check: bool,
    /// 마지막으로 물은 때
    asked: Option<Instant>,
    /// 받을 수 있는 새 버전 ('나중에'를 눌러 칩이 없어도 설정에서는 보인다)
    offer: Option<Offer>,
    /// 칩에 보이는 단계
    stage: Option<Stage>,
    /// 새 버전으로 바꿔 넣었고, 하던 일이 끝나면 이 파일로 다시 켠다
    restart: Option<PathBuf>,
}

impl UpdateState {
    pub(super) fn load() -> UpdateState {
        UpdateState { check: Prefs::load().check, asked: None, offer: None, stage: None, restart: None }
    }
}

impl App {
    /// 처음 확인을 예약한다 (init에서 한 번)
    pub(super) fn update_start(&mut self) {
        if updater::enabled() {
            let wait = if update::test_base().is_some() { 1 } else { update::FIRST_CHECK_SECS };
            set_timer(self.hwnd, TIMER_UPDATE, (wait * 1000) as u32);
        }
    }

    pub(super) fn on_update_timer(&mut self) {
        if self.update.restart.is_some() {
            return self.update_restart();
        }
        set_timer(self.hwnd, TIMER_UPDATE, (update::CHECK_EVERY_SECS * 1000) as u32);
        // 꺼 두었거나, 이미 알리고 있거나 받는 중이면 묻지 않는다
        if self.update.check && self.update.stage.is_none() {
            self.update_look(false);
        }
        if updater::ask_for_test() && self.settings.is_none() {
            self.open_settings(settings_ui::Page::About);
            self.update_ask();
        }
    }

    fn update_look(&mut self, by_hand: bool) {
        self.update.asked = Some(Instant::now());
        shell::spawn_post(self.hwnd, crate::WM_APP_UPDATE, false, move || Some(UpdateMsg::Checked { found: updater::check(), by_hand }));
    }

    /// 설정의 '지금 확인': 알리기를 꺼 두었어도 한 번 묻고, 결과를 그 줄에 보인다
    pub(super) fn update_ask(&mut self) {
        if self.update_by_hand() == Some(ByHand::Asking) {
            return;
        }
        // 개발용 빌드와 시험 창은 눌러도 묻지 않는다
        if !updater::enabled() {
            return self.set_update_by_hand(Some(ByHand::Unknown));
        }
        self.set_update_by_hand(Some(ByHand::Asking));
        self.update_look(true);
    }

    /// 창에 돌아왔다: 마지막으로 물은 지 잠시 지났으면 바로 확인한다 (처음 확인은 update_start가 예약해 두었다)
    pub(super) fn update_back(&mut self) {
        if self.update.stage.is_none() && self.update.asked.is_some_and(|t| t.elapsed().as_secs() >= update::back_secs()) {
            self.on_update_timer();
        }
    }

    pub(super) fn on_update(&mut self, msg: UpdateMsg) {
        match msg {
            UpdateMsg::Checked { found, by_hand } => {
                if by_hand {
                    self.set_update_by_hand(match &found {
                        Ok(Some(_)) => None,
                        Ok(None) => Some(ByHand::Latest),
                        Err(_) => Some(ByHand::Unknown),
                    });
                }
                // 묻는 동안 끄거나 누른 것은 그대로 둔다. 직접 누른 확인은 알리기를 꺼 두었어도 받는다 (칩 없이 설정에만 보인다)
                if self.update.stage.is_some() || !(self.update.check || by_hand) {
                    return;
                }
                let offer = found.ok().flatten();
                let tell = offer.as_ref().filter(|o| Prefs::load().may_tell(o.version, update::now())).map(|o| o.version);
                if offer.is_some() {
                    self.update.offer = offer;
                }
                self.update_stage(tell.map(Stage::Ready));
                if (tell.is_some() || by_hand && self.update.offer.is_some()) && updater::press_for_test() {
                    self.update_press();
                }
            }
            UpdateMsg::Got(p) => {
                if matches!(self.update.stage, Some(Stage::Getting(_))) {
                    self.update_stage(Some(Stage::Getting(p)));
                }
            }
            UpdateMsg::Fetched(Ok(dir)) => {
                // 받는 동안 시작한 파일 작업이 있으면 바꾸지 않고 다시 누르게 한다
                if crate::quit_would_lose_work(self.hwnd) {
                    updater::discard(&dir);
                    return self.update_trouble(Trouble::Busy);
                }
                self.update_stage(Some(Stage::Installing));
                shell::spawn_post(self.hwnd, crate::WM_APP_UPDATE, false, move || {
                    let r = updater::install(&dir);
                    updater::discard(&dir);
                    Some(UpdateMsg::Installed(r))
                });
            }
            UpdateMsg::Installed(Ok(exe)) => {
                self.update.restart = Some(exe);
                self.update_restart();
            }
            UpdateMsg::Fetched(Err(t)) | UpdateMsg::Installed(Err(t)) => self.update_trouble(t),
        }
    }

    /// 새 버전으로 다시 켠다. 바꾸는 사이에 시작한 일이 있으면 끝날 때까지 1초마다 다시 본다
    fn update_restart(&mut self) {
        if crate::quit_would_lose_work(self.hwnd) {
            set_timer(self.hwnd, TIMER_UPDATE, 1000);
            return;
        }
        kill_timer(self.hwnd, TIMER_UPDATE);
        let Some(exe) = self.update.restart.take() else { return };
        if updater::restart(&exe) {
            self.quit();
        } else {
            self.update.offer = None;
            self.update_stage(None);
            self.update_say(update::RESTART_YOURSELF);
        }
    }

    /// 칩이나 설정의 '업데이트'를 눌렀다
    pub(super) fn update_press(&mut self) {
        match (self.update.stage, self.update.offer.clone()) {
            (Some(Stage::Getting(_) | Stage::Installing), _) => {}
            (Some(Stage::Failed), _) | (_, None) => {
                self.update_stage(None);
                self.pending.push(Deferred::Settings { ctl: settings_ui::Ctl::Releases, index: 0, pt: POINT::default() });
            }
            (_, Some(offer)) => {
                if crate::quit_would_lose_work(self.hwnd) {
                    return self.update_say(Trouble::Busy.text());
                }
                self.update_stage(Some(Stage::Getting(0)));
                let owner = shell::SendHwnd(self.hwnd);
                shell::spawn_post(self.hwnd, crate::WM_APP_UPDATE, false, move || {
                    Some(UpdateMsg::Fetched(updater::fetch(&offer, |p| shell::post_box(owner.get(), crate::WM_APP_UPDATE, Box::new(UpdateMsg::Got(p))))))
                });
            }
        }
    }

    /// 칩의 ×: 새 버전 알림은 하루 미루고, 실패 알림은 지운다
    pub(super) fn update_later(&mut self) {
        if let Some(Stage::Ready(v)) = self.update.stage {
            let _ = Prefs::change(|p| p.put_off(v, update::now()));
        }
        self.update_stage(None);
    }

    /// 설정의 켜고 끄기. 켜면 바로 확인한다
    pub(super) fn set_update_check(&mut self, on: bool) {
        if let Err(e) = Prefs::change(|p| {
            p.check = on;
            p.later = None;
        }) {
            return self.settings_note(format!("설정을 저장하지 못했어요: {}", sakadu::errtext::io(&e)));
        }
        self.update.check = on;
        if on {
            if updater::enabled() && self.update.restart.is_none() {
                self.on_update_timer();
            }
        } else if self.update.stage.is_some_and(Stage::is_idle) {
            self.update_stage(None);
            self.update.offer = None;
        }
    }

    fn update_trouble(&mut self, t: Trouble) {
        // 바쁜 것은 실패가 아니다: 알림을 그대로 두어 다시 누를 수 있게 한다
        let next = match (&self.update.offer, t) {
            (Some(o), Trouble::Busy) => Stage::Ready(o.version),
            _ => Stage::Failed,
        };
        self.update_stage(Some(next));
        self.update_say(t.text());
    }

    /// 까닭은 지금 칸의 알림으로 (설정 창이 열려 있으면 그 안에) 알린다
    fn update_say(&mut self, text: &str) {
        if self.settings.is_some() {
            self.settings_note(text.to_string());
        } else {
            self.flash(self.active, text);
        }
    }

    fn update_stage(&mut self, stage: Option<Stage>) {
        if self.update.stage != stage {
            crate::diag::log(|| format!("update stage: {stage:?}"));
            self.update.stage = stage;
            self.invalidate();
        }
    }

    /// 설정 › 정보에 보일 (단계, 받을 수 있는 버전)
    pub(super) fn update_info(&self) -> (Option<Stage>, Option<update::Version>) {
        (self.update.stage, self.update.offer.as_ref().map(|o| o.version))
    }

    // ---------- 칩 ----------

    pub(super) fn update_chip(&self) -> Option<UpdateChip> {
        let stage = self.update.stage?;
        let w = |s: String| self.gfx.measure(&s, Font::Normal);
        update_chip(self.toolbar_spec().left, self.toolbar().layout, w(stage.text()), w(stage.short()), stage.is_idle())
    }

    pub(super) fn update_hit(&self, x: f32, y: f32) -> Option<Hit> {
        let c = self.update_chip()?;
        if c.close.contains(x, y) {
            return Some(Hit::UpdateClose);
        }
        c.chip.contains(x, y).then_some(Hit::Update)
    }

    pub(super) fn paint_update(&self) {
        let (Some(c), Some(stage)) = (self.update_chip(), self.update.stage) else { return };
        let hover = match self.hover {
            Hit::Update if stage.is_idle() => ChipHover::Text,
            Hit::UpdateClose => ChipHover::Close,
            _ => ChipHover::None,
        };
        paint_update_chip(&self.gfx, &self.theme, &c, stage, hover);
    }

    pub(super) fn update_chip_tip(&self, close: bool) -> Option<(R, String)> {
        let c = self.update_chip()?;
        if close {
            let text = if matches!(self.update.stage, Some(Stage::Ready(_))) { update::LATER_TIP } else { "닫기" };
            return Some((c.close, text.to_string()));
        }
        Some((c.chip, self.update.stage?.tip()?.to_string()))
    }
}
