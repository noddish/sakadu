# 사카두 Windows 코드 중복 조사 보고서

> [v0.25.1 중복 코드와 성능 점검](duplication-report-v0.25.1.md)에서 아래 40개 항목의 후속 결과와 Mac·Office 조사 내용을 볼 수 있다.

- 기준: `main` v0.19.0 (커밋 `402e2de`), 2026-12-12 조사
- 대상: `src/app/`, `src/ui/`, `src/app.rs`, `src/ui.rs`, `src/main.rs`, 최상위 `src/*.rs` (약 46,000줄, 85개 파일)
- 제외: `src/mac/`, `office/`
- 코드는 고치지 않았다. 아래 "줄어드는 줄 수"는 손으로 센 추정치이고, 컴파일해 본 값이 아니다.

## 읽기 전에: 용어

| 용어 | 뜻 |
|---|---|
| 헬퍼(helper) 함수 | 여러 곳에서 똑같이 쓰는 몇 줄을 한 함수로 묶은 것 |
| 매크로(`macro_rules!`) | 모양이 같은 코드를 자동으로 찍어 내는 Rust 문법. 함수로 못 묶는 반복(예: enum 정의)에 쓴다 |
| RAII 가드 / `Drop` | 값이 사라질 때 자동으로 정리(핸들 닫기 등)하는 Rust 방식 |
| 핸들(HANDLE) | Windows가 열어 준 파일·프로세스 등을 가리키는 번호. 다 쓰면 `CloseHandle`로 닫아야 한다 |
| DIP | 화면 배율(DPI)과 상관없는 논리 좌표. 실제 픽셀 ÷ (DPI/96) |
| UTF-16 / LE·BE | Windows 문자열 형식 / 바이트 순서(작은 쪽 먼저·큰 쪽 먼저) |
| COM, WIC | Windows 부품 호출 방식 / Windows 그림 읽기 기능 |
| 공통 lib | `src/lib.rs`에 묶여 맥 버전과 같이 쓰는 모듈(`util`, `pane`, `ui` 등) |

위험도: **낮음** = 복사본이 똑같아 기계적으로 묶을 수 있음 · **중간** = 복사본끼리 미세한 차이가 있어 하나로 정할 때 동작이 바뀔 수 있음 · **높음** = 구조를 크게 바꿔야 함 (이번 조사에서 '높음'은 없음)

## 요약

- 후보 **40개**, 모두 합쳐 대략 **900~1,000줄** 줄일 수 있다고 추정 (전체의 약 2%).
- 가장 큰 덩어리는 네 가지다.
  1. **Win32 호출 반복**: 타이머, 핸들 닫기, 스레드 생성 후 결과 보내기, 좌표 변환
  2. **그리기 반복**: 떠 있는 카드, 포커스 테두리, 스크롤 계산
  3. **설정 파일 저장·불러오기 반복**
  4. **이미 있는 함수를 다시 만든 곳**: `post`=`shell::post_box`, 날짜 계산, `edit_sel`, `mix`, `config_dir`
- `app/*`와 `ui/*`에 이름이 같은 파일(`preview_card`, `side_flow`, `start`, `commands`, `paint`)은 **중복이 아니다**. `ui/`가 그리기·계산 모델이고 `app/`은 Win32 입력과 상태를 맡는 정상적인 역할 분담이다.

---

## 후보 목록 (효과 큰 순)

### 1. 설정 파일 경로·저장·불러오기 반복 — 약 55줄 · 위험 중간

- **위치**
  - 같은 모양의 `file_path()`, `save()`, `load()`가 여섯 모듈에 있다.
    - [session.rs:110](../src/session.rs#L110)
    - [workspaces.rs:160](../src/workspaces.rs#L160)
    - [favorites.rs:293](../src/favorites.rs#L293)
    - [keys.rs:361](../src/keys.rs#L361)
    - [tops.rs:51](../src/tops.rs#L51)
    - [folders.rs:382](../src/folders.rs#L382)
  - 머리글(BOM 제거 → 첫 줄 비교) 확인도 같은 모양으로 반복된다.
    - `session.rs:195`
    - `workspaces.rs:204`
    - `tops.rs:85`
    - `keys.rs:333`
    - `folders.rs:406`
    - `favorites.rs:309`, `:342`
- **중복 내용**
  - 여섯 곳 모두 `file_path().ok_or_else(|| std::io::Error::other("APPDATA 없음"))?; write_config(..)`와 같은 줄을 쓴다.
  - [folders.rs:383](../src/folders.rs#L383)은 `util::config_dir()`를 쓰지 않고 `APPDATA`를 직접 읽는다. 이미 있는 함수를 다시 만든 경우다.
- **제안**: `util.rs`에 다음을 둔다.
  - `config_file(name)`
  - `save_config(name, text)`
  - `load_config(name, parse)`: 읽기에 실패하면 `keep_aside`를 부른다.
  - `config_lines(text, header)`
- **주의**
  - `keys.rs`와 `folders.rs`는 머리글을 못 알아봐도 원본을 옆에 남기지 않고(`keep_aside`를 안 함) 기본값으로 시작한다. 그래서 다음 저장 때 사용자 파일을 덮어쓴다. 합치면 이 동작이 바뀐다(개선이지만 의도 확인 필요).
  - `favorites`는 빈 파일도 정상으로 본다.

### 2. 백그라운드 스레드 → 결과를 창 메시지로 보내기 — 약 45줄 · 위험 낮음

- **위치**
  - 스레드를 만들어 결과를 창으로 보내는 같은 모양이 15곳 가까이 있다.
    - [app/preview.rs:266](../src/app/preview.rs#L266)
    - `preview.rs:284`, `:303`, `:313`, `:423`, `:450`, `:461`, `:471`
    - `app/palette.rs:117`, `:1180`
    - `app/sidebar.rs:134`
    - `app.rs:711`, `:841`
    - `app/gif.rs:144`
  - **완전히 같은 함수가 두 개 있다**: [app.rs:778 `post`](../src/app.rs#L778)와 [shell.rs:1074 `post_box`](../src/shell.rs#L1074)는 글자까지 같다.
- **중복 내용**: `let owner = shell::SendHwnd(hwnd); std::thread::spawn(move || { [ComInit::sta()]; ...; post(owner.get(), WM_APP_X, Box::new(..)) })`
- **제안**
  - `app.rs`의 `post`를 지우고 `shell::post_box`를 쓴다.
  - 그다음 `shell::spawn_post(hwnd, msg, com: bool, f: impl FnOnce() -> Option<T>)`를 만든다.
- **주의**
  - COM 초기화는 일부 작업에만 들어 있다.
  - `spawn_dims`는 결과가 없으면 아무것도 보내지 않는다. 그래서 `f`가 `Option`을 돌려주게 한다.

### 3. 타이머 켜기·끄기 — 약 40줄 · 위험 낮음

- **위치**
  - `SetTimer`는 40곳, `KillTimer`는 42곳에서 부른다.
    - `app/messages.rs` 약 20곳
    - `app/sidebar.rs:457~776` 약 15곳
    - `app/palette.rs:459~955`
    - `app/preview.rs:670~1032`
    - `app/edits.rs`, `gif.rs`, `load.rs`, `paint.rs`, `preview_card.rs`, `quick_look.rs`, `strip_drag.rs` 등
  - 예: [app/sidebar.rs:457](../src/app/sidebar.rs#L457)
- **중복 내용**: 대부분 `unsafe { let _ = KillTimer(Some(self.hwnd), ID); }`처럼 3줄짜리 블록이다.
- **제안**
  - `App::set_timer(&self, id, ms)`와 `App::kill_timer(&self, id)`를 만든다.
  - `self`를 빌릴 수 없는 곳에는 `timer(hwnd, id, ms)`와 `untimer(hwnd, id)`를 둔다.
- **주의**: 단순 포장이라 동작 차이가 없다. `popup.rs`는 자기 창 핸들을 쓰므로 그대로 둔다.

### 4. 핸들 닫기(`CloseHandle`) 가드가 다섯 벌 — 약 40줄 · 위험 낮음~중간

- **위치**
  - 똑같은 `Drop` 가드 구조체가 다섯 벌 있다.
    - [acl.rs:32 `Token`](../src/acl.rs#L32)
    - [service.rs:773 `PipeHandle`](../src/service.rs#L773)
    - [thumbs.rs:485 `KillJob`](../src/thumbs.rs#L485)
    - [main.rs:409 `Process`](../src/main.rs#L409)
    - [index.rs:676 `VolumeHandle`](../src/index.rs#L676)
  - 손으로 `CloseHandle`을 부르는 곳도 있다. 중간에 `return`하면 핸들이 새기 쉽다.
    - `folders.rs:310`, `:350`
    - `office.rs:164`
    - `main.rs:419`
    - `undo.rs:72`, `:99`, `:109`
- **중복 내용**: 다섯 가드가 모두 `impl Drop { fn drop(&mut self) { unsafe { let _ = CloseHandle(self.0); } } }` 한 가지다.
- **제안**
  - 새 `src/win.rs`(Windows 전용 공통 모듈)에 `pub struct OwnedHandle(HANDLE)`를 둔다. `Drop`과 `Send`를 구현한다.
  - 또는 표준 라이브러리의 `std::os::windows::io::OwnedHandle`을 쓴다.
  - 함께 쓸 함수 `open_meta(path, access, flags)`도 만든다. 공유 플래그를 모두 켜고 파일을 여는 같은 호출이 `undo.rs:60`, `acl.rs:400`, `folders.rs:298`에 반복된다.
- **주의**: `StartupLock`(main.rs:483)은 닫기 전에 `ReleaseMutex`가 필요해 따로 둔다.

### 5. 떠 있는 카드 그리기(그림자 → 바탕 → 테두리) — 약 35줄 · 위험 중간

- **위치**: 열한 곳.
  - [ui/commands.rs:319](../src/ui/commands.rs#L319)
  - `ui/menu.rs:270`
  - `ui/preview_card.rs:119`
  - `ui/side_flow.rs:255`
  - `app/paint.rs:106`, `:282`
  - `app/sidebar.rs:818`, `:998`
  - `app/strip_drag.rs:157`
  - [app/preview.rs:1171](../src/app/preview.rs#L1171)
  - [app/settings_ui.rs:954](../src/app/settings_ui.rs#L954)
- **중복 내용**: `if !t.high_contrast { soft_shadow(..) } g.fill_round(r, rad, t.pane); g.stroke_round(r.inset(0.5,0.5), rad, border, 1.0)`
  - `preview.rs:1171`과 `settings_ui.rs:954`는 테두리 색(`pane_border`/`border`)만 다르다.
- **제안**: `ui.rs`에 `pub fn card(g, t, r, radius, shadow: Option<(f32,f32)>, border: Option<Color>)`를 둔다.
- **주의**: 복사본마다 다음이 다르다. 인자로 그대로 넘겨야 화면이 바뀌지 않는다.
  - 테두리를 그리는 조건: 항상 / 고대비만 / 고대비·다크
  - 테두리 색
  - 그림자 깊이: `(6.0, 0.06)`이 상수 대신 숫자로 적혀 있다.

### 6. 확장자 뽑기와 파일 종류 캐시 — 약 35줄 · 위험 중간

- **위치**
  - 확장자 함수가 여러 벌 있다.
    - [app.rs:800 `ext_of_name`](../src/app.rs#L800)
    - [app/preview.rs:348 `ext_of`](../src/app/preview.rs#L348)
    - `thumbs.rs:126 ext_lower`
    - `listing.rs:113 Entry::ext_lower`
  - 줄 안에 직접 쓴 곳도 있다.
    - `app/palette.rs:1070`, `:1219`
    - `app/sidebar.rs:800`, `:962`
    - `app/commands.rs:229`
  - 종류 캐시를 다시 구현한 곳도 있다. `types.entry(key).or_insert_with(|| shell::type_info(..))`가 8곳에 있고, 이미 `app.rs:623 type_info`와 `sidebar.rs:877 type_icon` 헬퍼가 있다.
    - `palette.rs:1070`, `:1219`
    - `sidebar.rs:800`
    - `preview.rs:927`, `:991`, `:1001`
- **제안**
  - `util::ext_lower(name)` 하나로 모은다.
  - `App::type_of(ext, dir) -> (String, i32)`를 만들고 `type_icon`은 그 위에 올린다.
- **주의**
  - `.gitignore`의 확장자가 복사본마다 다르다. `ext_of_name`은 `""`, 나머지는 `"gitignore"`를 돌려준다.
  - 소문자 변환도 ASCII 방식과 유니코드 방식이 섞여 있다.
  - 이름 바꾸기 확장자 경고(`edits.rs:359`)는 `ext_of_name`의 규칙에 기대므로, 규칙을 정하고 합쳐야 한다.

### 7. 화면·커서 좌표 → DIP 변환 — 약 30줄 · 위험 낮음

- **위치**
  - `ScreenToClient`를 부른 뒤 `pt.x as f32 / self.scale()`로 나누는 모양이 반복된다.
    - [app/messages.rs:958](../src/app/messages.rs#L958)
    - `messages.rs:1033`, `:1058`, `:1075`
    - `app/caption.rs:94`
    - `app/dragdrop.rs:11`
    - `app/edits.rs:84`
    - `app/paint.rs:14`
    - `app/fav_ui.rs:348`
    - `app/sidebar.rs:575`
  - 이 중 세 곳은 `WindowFromPoint(pt) == self.hwnd` 검사까지 똑같이 붙어 있다.
- **제안**: `app.rs`의 `dip()` 옆에 다음을 둔다.
  - `screen_dip(pt)`
  - `cursor_dip() -> Option`
  - `cursor_dip_in_window() -> Option`
- **주의**: `GetCursorPos`가 실패하면 일부는 (0,0)을 쓰고 일부는 그만둔다. 두 가지 판을 둔다.

### 8. 입력 상자(Edit) 다루기 — 약 30줄 · 위험 낮음

- **위치**
  - 글자 넣기와 선택(`SetWindowTextW` + `EM_SETSEL`) 쌍
    - `app/edits.rs:211`, `:309`, `:403`, `:427`
    - `app/workspace_ui.rs:183`
    - `app/fav_ui.rs:499`, `:714`
    - `app/palette.rs:396`, `:423`
    - `app/commands.rs:37`, `:209`
  - 안내 문구(`EM_SETCUEBANNER`): `app.rs:1110`(3번), `edits.rs:260`
  - 선택 부분 바꾸기(`EM_REPLACESEL`): `modal.rs:559`, `:567`
  - **다시 구현**: [app/palette.rs:246 `edit_has_selection`](../src/app/palette.rs#L246)은 [app.rs:791 `edit_sel`](../src/app.rs#L791)과 같은 호출이다.
- **제안**: `app.rs`의 `edit_text` 옆에 다음을 둔다.
  - `set_edit(h, text, sel)`
  - `set_cue(h, cue)`
  - `replace_sel(h, s)`
  - `edit_has_selection`은 `let (a, b) = edit_sel(h); a != b`로 바꾼다.

### 9. 스크롤 계산: 범위 제한, 보이게 하기, 스크롤 막대 — 약 30줄 · 위험 중간

- **위치**
  - 범위 제한 `(content - view).max(0.0)` 후 `clamp`
    - `app/palette.rs:492`, `:662`
    - `app/preview.rs:1155`, `:1384`
    - `app/settings_ui.rs:657`
    - `app/sidebar.rs:351`
    - `ui/commands.rs:263`
  - 항목이 보이게 스크롤(reveal): 여섯 벌
    - [ui/commands.rs:267](../src/ui/commands.rs#L267)
    - `ui/menu.rs:203`
    - `app/start.rs:190`
    - `app/scroll.rs:85`
    - `app/palette.rs:654`
    - `app/sidebar.rs:358`
    - `app/settings_ui.rs:1225`
  - 스크롤 막대 손잡이 길이·위치
    - `ui.rs:462`, `:695`, `:824`
    - `ui/menu.rs:330`
    - `app/palette.rs:1099`
- **제안**: `ui.rs`에 다음을 둔다.
  - `clamp_scroll(scroll, content, view)`
  - `reveal(scroll, top, bottom, view_t, view_b)`
  - `thumb_span(track, view, content, scroll, min)`
- **주의**: 여백 크기(8px·16px), 화면 좌표와 칸 좌표, 최소 손잡이 길이, `.min(track)` 상한이 있는지가 곳마다 다르다. 단순 범위 제한부터 하는 게 안전하다.

### 10. HBITMAP → BGRA 픽셀 변환 — 약 30줄 · 위험 낮음~중간

- **위치**: [shell.rs:596 `bitmap_icon`](../src/shell.rs#L596)이 [thumbs.rs:654 `read_bitmap` + `fix_alpha`](../src/thumbs.rs#L654)를 거의 그대로 다시 구현했다.
- **중복 내용**: `GetObjectW` → 위아래 뒤집은 `BITMAPINFO` → `GetDIBits` → 알파 미리 곱하기.
- **제안**: `bitmap_icon`이 `thumbs::read_bitmap`을 부르고, 앞뒤의 특수 핸들 검사와 256px 제한만 남긴다.
- **주의**: 반올림이 다르다. shell은 `v*a/255`, thumbs는 `(v*a+127)/255`다. 아이콘 색이 최대 1단계 달라질 수 있다.

### 11. 테스트용 임시 폴더 도우미 — 약 30줄 (테스트 코드) · 위험 낮음

- **위치**
  - `fn temp_dir`가 네 곳에 있다.
    - `defaultfm.rs:431`
    - `folders.rs:417`
    - `page.rs:127`
    - `thumbs.rs:748`
  - `ws_icon.rs:238`에는 `struct Temp`가 있다. `Drop`할 때 지운다.
  - 그 밖에 `temp_dir().join(format!(..))`이 16개 파일에서 32번 쓰인다.
- **제안**: `ws_icon`의 `Temp`를 `#[cfg(test)] mod testutil`로 옮겨 모두 같이 쓴다.

### 12. 이름 바꾸기 시작 흐름 세 벌 — 약 25줄 · 위험 중간

- **위치**: 세 함수의 본문이 거의 같다.
  - [app/fav_ui.rs:486 `begin_pin_rename`](../src/app/fav_ui.rs#L486)
  - [app/fav_ui.rs:700 `begin_fav_rename`](../src/app/fav_ui.rs#L700)
  - `app/workspace_ui.rs:169 begin_workspace_rename`
- **중복 내용**: 앞의 두 함수는 항목을 고르는 한 줄(`set_top` / `fav_select`)과 `EditMode` 종류만 다르다. 이어지는 순서는 같다.
  1. 진행 중인 편집 취소
  2. 팔레트 닫기
  3. 패널 고정
  4. 글자 넣고 모두 선택
  5. 배치
  6. 포커스
  7. 다시 그리기
- **제안**: `fn begin_side_rename(&mut self, mode, name, select: impl FnOnce(&mut Self))`를 만든다.
- **주의**
  - workspace 판은 `close_palette`를 부르지 않는다.
  - workspace 판은 `layout_edits`를 글자 넣기 **전에** 부른다. 주석상 좁은 상자 스크롤 문제 때문이라고 한다. fav/pin 판은 순서가 반대라 같은 문제가 있을 수 있다(미검증, 아래 '범위 밖' 참고).

### 13. 바이트 읽기와 UTF-16LE 디코딩 — 약 25줄 · 위험 낮음

- **위치**
  - 리틀엔디언 읽기: [cfb.rs:52 `u16_at`/`u32_at`](../src/cfb.rs#L52)와 [index.rs:215 `u16_at`/`u32_at`/`u64_at`](../src/index.rs#L215)가 같다. `folders.rs:361`에도 클로저로 들어 있다.
  - 빅엔디언 읽기: `psd.rs:152 be16`/`be32`, `ws_icon.rs:131` 클로저
  - UTF-16LE 바이트를 문자열로 바꾸는 코드
    - `cfb.rs:125`
    - `index.rs:239`
    - `folders.rs:364`
    - `origin.rs:22`
    - `thumbs.rs:169`
    - `app/preview.rs:385`
  - 거꾸로 바꾸는 코드: `shell.rs:1353 utf16_bytes`
- **제안**: 공통 lib에 `src/bytes.rs`를 새로 만든다.
  - `le16`/`le32`/`le64`/`be16`/`be32(b, at)`
  - `utf16le_lossy(b) -> String`
  - `utf16le_bytes(s) -> Vec<u8>`
- **주의**: `cfb`는 이름 길이만큼 잘라서 넘겨야 한다.

### 14. 날짜 계산이 두 벌 — 약 22줄 · 위험 낮음

- **위치**
  - [listing.rs:448 `civil_from_days`](../src/listing.rs#L448)는 [group.rs:243 `civil_from_days`](../src/group.rs#L243)와 같다.
  - [listing.rs:471 `day_number`](../src/listing.rs#L471)는 [group.rs:257 `days_from_civil`](../src/group.rs#L257)과 같다.
  - `listing.rs:466`의 숫자 `134_774`는 `group.rs:68`의 `DAYS_TO_1970` 상수와 같은 값이다.
- **중복 내용**: 쓰는 식만 조금 다르고 결과는 같다. 한쪽은 `div_euclid`, 다른 쪽은 `if z>=0`로 계산한다.
- **제안**: `listing`의 복사본을 지우고 `crate::group::{civil_from_days, days_from_civil, DAYS_TO_1970}`를 부른다.
- **주의**: 두 쪽 모두 왕복 테스트가 있어 확인이 쉽다.

### 15. 세션·작업 공간에서 칸 상태 복원 — 약 20줄 · 위험 중간

- **위치**
  - [app.rs:933](../src/app.rs#L933)와 `app.rs:990`
  - `app/workspace_ui.rs:388`
  - `Layout::ALL[(x as usize).min(4)]`는 `ws_rail.rs:73`에도 있다.
- **중복 내용**: 아래 계산이 반복된다.
  - 탭 목록과 활성 탭 범위 제한
  - `Arrange::from_code`
  - `cols.clamp(60, 400)`
  - `ViewMode::from_code`
  - `Layout::ALL[..min(4)]`
  - `split.clamp(0.15, 0.85)`
- **제안**: 다음 함수로 묶는다.
  - `pane_from_state(..)`
  - `layout_of(code)`
  - `clamp_split(..)`
- **주의**: 탭이 없을 때의 기본 위치가 다르다(Computer / Start). 열 너비 기본값도 다르다.

### 16. WIC(그림 읽기) 준비와 메모리에서 디코딩 — 약 20줄 · 위험 낮음

- **위치**
  - `CoCreateInstance(&CLSID_WICImagingFactory, ..)`를 아홉 곳에서 부른다.
    - `thumbs.rs:179`, `:218`, `:250`, `:433`, `:498`, `:564`
    - `app/preview.rs:289`
    - `app/media.rs:332`
    - `gfx.rs:205`
  - 스트림 생성 → 디코더 → 첫 장을 읽는 흐름이 `thumbs.rs:178`, `:256`, `:497`에 반복된다.
- **제안**: `thumbs.rs`에 `wic() -> Option<IWICImagingFactory>`와 `decode_bytes(&wic, bytes, px)`를 둔다.

### 17. `PWSTR` → `String` + `CoTaskMemFree` — 약 20줄 · 위험 낮음

- **위치**
  - 같은 변환이 여러 곳에 있다.
    - `shell.rs:45`, `:782`, `:1110`, `:1267`
    - `service.rs:626`
    - `undo.rs:354 name_of`
    - `archive.rs:61`
  - [service.rs:625 `install_dir`](../src/service.rs#L625)는 이미 있는 [shell.rs:782 `known_folder`](../src/shell.rs#L782)를 다시 구현했다.
- **제안**
  - `shell::take_pwstr(p) -> Option<String>`를 만든다.
  - `undo::name_of`는 `shell::display_name`으로 올린다.
  - `install_dir`는 `known_folder`를 부른다.

### 18. 설정 화면 선택지 표 — 약 30줄 · 위험 낮음

- **위치**
  - [app/settings_ui.rs:316](../src/app/settings_ui.rs#L316)에서 같은 모양이 세 무리로 반복된다.
    - `X.iter().position(..)` 9번
    - `:333`의 `X.iter().map(|t| t.1.to_string())` 8번
    - `:724`의 `X[i.min(X.len()-1)].0` 9번
  - `:1181`에는 각 선택지 개수를 손으로 적은 표가 있다. 원본 표와 따로 맞춰야 한다.
  - 크기 계산이 `:537~574`(`settings_items`)와 `:1272`(`widget_size`)에 두 벌 있다. 주석에 "둘이 같아야 한다"고 적혀 있다.
- **제안**
  - 제네릭(여러 타입에 쓰는) 함수 `opt_index`, `opt_labels`, `opt_at`을 만든다.
  - 개수는 원본 표에서 계산한다.
  - `settings_items`는 이미 구한 `widget_size` 값을 쓴다.

### 19. 목록 항목 바탕, 입력 상자 테두리, 포커스 테두리 — 약 30줄 · 위험 낮음

- **위치**
  - 선택/호버 바탕 + 드롭/포커스 테두리 10줄이 똑같이 세 번 나온다.
    - [ui/paint.rs:502](../src/ui/paint.rs#L502)
    - `ui/paint.rs:526`
    - `ui/paint.rs:557`
  - 입력 상자 테두리
    - `ui/paint.rs:629`
    - `app/sidebar.rs:1008`, `:1061`, `:1118`
  - 포커스 테두리 `stroke_round(r.inset(FOCUS_W/2..), .., t.focus, FOCUS_W)`
    - `ui/paint.rs:510`, `:534`, `:565`
    - `ui/start.rs:326`
    - `app/sidebar.rs:1067`, `:1115`, `:1133`, `:1150`
  - 더 넓게 보면 "사각형 안쪽에 선 긋기"(`stroke_round(r.inset(w/2, w/2), .., w)`)가 57번 나온다.
- **제안**
  - `ui/paint.rs`에 `item_bg(..)`를 둔다.
  - `ui.rs`에 `edit_frame(g, t, r)`과 `focus_ring(g, t, r, radius)`를 둔다.
  - `Canvas`에 기본 메서드 `stroke_in(r, radius, c, w)`를 추가한다.

### 20. `gfx.rs` 안의 DirectWrite·비트맵 반복 — 약 40줄 · 위험 낮음

- **위치**: 모두 `gfx.rs`(그리기 모듈) 안이다.
  - BGRA 비트맵 만들기 세 벌: [gfx.rs:779](../src/gfx.rs#L779), `:857`, `:898`
  - 시스템 글꼴 모음 + `FindFamilyName` 세 벌: `:159`, `:249`, `:283`
  - 사용자 로캘 버퍼: `:255`와 `:322`가 같다.
  - 말줄임 설정 세 벌: `:348`, `:361`, `:368`
  - 글리프 크기 `match`: `:602`와 `:626`
  - 썸네일 캐시 사용 시각 갱신 세 벌: `:801`, `:808`, `:821`
  - `popup.rs:197`은 [gfx.rs:833 `Gfx::image`](../src/gfx.rs#L833)를 다시 구현했다. 불투명도만 다르다.
- **제안**: 아래 비공개 함수로 묶는다.
  - `bgra_bitmap(rt, w, h, px, alpha)`
  - `system_fonts`
  - `find_family`
  - `user_locale`
  - `set_ellipsis`
  - `glyph_px`: `draw.rs`의 `Font`에 두면 맥도 쓸 수 있다.
  - `touch`
  - `Gfx::image`에는 `opacity` 인자를 더한다.
- **주의**: 비디오 판은 `ALPHA_MODE_IGNORE`를 쓰고, 크기가 0이면 거른다.

### 21. 이름 붙은 enum의 `ALL`/`from_key` 판박이 — 약 25줄 · 위험 낮음

- **위치**
  - `ALL.into_iter().find(|k| k.key() == v).unwrap_or_default()` 모양이 반복된다.
    - `ui/rail.rs:32`
    - `ui/ws_switch.rs:20`
    - `group.rs:28`
    - `pane.rs:119`, `:743`
  - 이름표도 겹친다. [group.rs:36 `GroupKey::label`](../src/group.rs#L36)은 [pane.rs:127 `OrderKey::label`](../src/pane.rs#L127)의 다섯 글자를 다시 적었다. `order_key()`로 이미 짝지어 있다.
  - 색 계산 `ink_on`(흰/검 글자 고르기)이 `ui/rail.rs:161`과 `ui/ws_switch.rs:87`에 글자까지 같게 있다.
- **제안**
  - `macro_rules! keyed_enum`
  - `GroupKey::label = self.order_key().map_or("없음", OrderKey::label)`
  - `palette::ink_on(bg)`

### 22. `impl Canvas for Gfx`가 같은 이름 메서드로 그대로 넘기기만 함 — 약 25줄 · 위험 중간

- **위치**: [gfx.rs:22~58](../src/gfx.rs#L22)
- **제안**: 몸체를 trait 구현으로 옮기고, 같은 이름의 고유 메서드는 지운다.
- **주의**: `app/*`에서 `gfx.fill(..)`을 부르는 모든 파일에 `use sakadu::ui::Canvas`가 필요해진다. `fit_name`에는 캐시를 쓰는 별도 구현이 있다.

### 23. 창 클래스 등록, 둥근 모서리, DWM 속성 — 약 25줄 · 위험 낮음

- **위치**
  - `WNDCLASSEXW` + `RegisterClassExW`
    - `popup.rs:559`
    - `app/quick_look.rs:76`
    - `main.rs:699`
  - `DwmSetWindowAttribute`
    - `window.rs:63`(3번)
    - `quick_look.rs:191`, `:284`
    - `popup.rs:684`, `:686`
  - `STATIC` 자식 창 만들기: [app.rs:964](../src/app.rs#L964)와 `quick_look.rs:285`. 인자는 부모 창만 다르다.
- **제안**: 새 `src/win.rs`에 다음을 둔다.
  - `register_class(name, proc, style)`
  - `dwm_set<T>(h, attr, &v)`: 크기를 `size_of::<T>()`로 계산하므로 하드코딩된 `4`도 없어진다.
  - `round_corners(h)`
  - `create_host(parent)`

### 24. 백그라운드 결과 처리 중 "모든 탭 다시 만들기" — 약 15줄 · 위험 낮음~중간

- **위치**
  - `app/tabs.rs:202`
  - `app/file_ops.rs:255`
  - `app/tabs.rs:286`
  - 모든 칸 범위 제한: `window.rs:180`, `workspace_ui.rs:437`
- **제안**: `App::rebuild_all_views()`와 `App::clamp_all()`를 만든다.

### 25. 페이드 효과 `push_fade`/`pop_fade` — 약 15줄 · 위험 중간

- **위치**
  - `view_menu.rs:193`
  - `commands.rs:236`
  - `paint.rs:97`, `:273`
  - `sidebar.rs:815`
- **제안**: `with_fade(g, at, ms, offset, body)`로 묶는다.
- **주의**: 클로저 안에서 `&mut self`를 빌리기 어려울 수 있다(빌림 검사기 문제).

### 26. "경로가 어떤 폴더 아래에 있나" 검사 다섯 벌 — 약 15줄 · 위험 중간

- **위치**
  - `query.rs:44 under`
  - `droptarget.rs:54 is_inside`
  - `folders.rs:172 is_within`
  - [archive_path.rs:51 `inner_path`](../src/archive_path.rs#L51)
  - `pane.rs:660 child_toward`
- **제안**: `util::rest_under(path, dir) -> Option<&str>` 하나로 모은다.
- **주의**: 복사본마다 다음이 다르다. 각 호출처의 의미를 지켜야 한다.
  - 같은 경로를 "안"으로 볼지
  - 대소문자 비교 방식(유니코드 / `eq_path`)
  - 구분자(`\` 고정 / 인자 / 자동)

### 27. 오류 메시지 만들기 — 약 20줄 · 위험 낮음(앞)·중간(뒤)

- **위치**
  - `errtext::hresult(e.code().0)`가 13번 나온다.
    - `service.rs` 7곳
    - `app/file_ops.rs:63`
    - `app/palette.rs:781`, `:792`
    - `listing.rs:234`
    - `archive.rs:26`: 비공개 `message`로 이미 한 번 감쌌다.
  - [fileops.rs:89 `reason`](../src/fileops.rs#L89)과 [errtext.rs:36 `io`](../src/errtext.rs#L36)가 같은 오류 종류를 따로 문장으로 옮긴다.
  - `"검색 폴더 목록을 저장하지 못했어요"` 문구가 세 곳에 있다: `palette.rs:564`, `settings_ui.rs:780`, `modal.rs:151`
- **제안**
  - `errtext::win(&windows::core::Error)`를 만든다. 공통 lib이므로 `#[cfg(windows)]`로 막는다.
  - `fileops::reason`은 자기만의 종류만 처리하고 나머지를 `errtext::io`에 넘긴다.
- **주의**: 뒤쪽은 사용자에게 보이는 문장이 바뀐다. 예: "항목을 찾을 수 없어요"와 "이 위치를 찾을 수 없어요".

### 28. 즐겨찾기 저장 실패 시 되돌리기, 옮기기 — 약 30줄 · 위험 낮음

- **위치**
  - `before = favs.clone()` → 저장 → 실패하면 되돌리고 알림, 이 흐름이 반복된다.
    - `app/fav_ui.rs:559`, `:627`, `:678`, `:693`
    - 작업 공간 판 `:579`
  - 행이 움직인 뒤의 마무리 네 줄
    - `fav_ui.rs:339`, `:369`, `:433`, `:648`
  - [favorites.rs:141 `move_item`](../src/favorites.rs#L141)과 `:157 move_item_to`는 위치 보정 한 줄만 다르다.
- **제안**
  - `save_favs_or_restore(before, verb)`
  - `side_rows_moved()`
  - `move_item`이 보정한 뒤 `move_item_to`를 부른다.

### 29. 미리보기 "다시 시작"과 "불러오는 중…" 지연 표시 — 약 22줄 · 위험 낮음

- **위치**
  - 다시 시작: [app/preview.rs:663](../src/app/preview.rs#L663), `:937`, `:1024`
  - 300ms 뒤 문구 표시 + 다시 그리기 타이머
    - `preview.rs:1275`, `:1287`, `:1303`
    - `app/preview_card.rs:287`
- **제안**: `Preview::restart()`와 `loading_due(since, hwnd) -> bool`을 만든다. 타이머는 각자 건다.

### 30. 키보드 커서 이동의 세 갈래 — 약 15줄 · 위험 낮음~중간

- **위치**: [app/messages.rs:1116~1169 `move_cursor_key`](../src/app/messages.rs#L1116)
- **중복 내용**: 묶음 보기, 가로 보기, 격자 보기가 PgUp, PgDn, Home, End 처리와 끝부분을 각각 되풀이한다.
- **제안**: 한 `match`로 목표 위치만 구한 뒤, 끝부분은 한 번만 쓴다.

### 31. 마우스 처리 자잘한 반복 — 약 30줄 · 위험 낮음

- **위치**
  - 창 위쪽 가장자리 크기 조절 판정: [app/caption.rs:93](../src/app/caption.rs#L93)과 `app/quick_look.rs:438`
  - `TrackMouseEvent`: `caption.rs:145`, `messages.rs:436`, `quick_look.rs:469`
  - 마우스 잡기·놓기(capture)
    - `messages.rs:354`, `:584`, `:790`
    - `fav_ui.rs:531`, `:914`, `:968`
  - LPARAM → 부호 있는 좌표
    - `loword`/`hiword`는 `app.rs:628`에 비공개로 있다.
    - `popup.rs:311`, `:318`, `tray.rs:129`는 이를 직접 다시 계산한다.
  - 분할선 끌기 비율: `messages.rs:311~325`에서 같은 식이 세 번 나온다.
- **제안**: 다음 함수로 묶는다.
  - `top_edge_hit`
  - `track_leave`
  - `App::capture`/`release_capture`
  - `point_of(lparam)`: 공통 `win.rs`
  - 비율은 한 번만 계산한다.

### 32. 확인 창(MessageBox)과 모니터 작업 영역 — 약 18줄 · 위험 낮음

- **위치**
  - `MessageBoxW(.., w!("Sakadu"), MB_YESNO|MB_ICONQUESTION) == IDYES`
    - `fav_ui.rs:100`
    - `modal.rs:49`, `:54`, `:148`
    - `workspace_ui.rs:464`
    - `settings_ui.rs:1409`
    - 그 밖에 알림 창 4곳
  - 작업 영역(`MONITORINFO`)
    - `main.rs:581 work_area`
    - `popup.rs:612`
    - `quick_look.rs:330`
- **제안**: `ask_yes(hwnd, text)`, `alert(..)`, `work_area(mon) -> Option<RECT>`

### 33. 검색 서비스 응답 해석, 관리자 권한 실행 — 약 16줄 · 위험 낮음

- **위치**
  - 응답 첫 줄 `OK` 확인: `service.rs:849`, `:885`, `:915`
  - 결과 줄 해석: `:853`, `:897`
  - 개수 한도 `.unwrap_or(100).min(500)`: `:233`, `:248`
  - `ShellExecuteW("runas", 자기 자신, "--install-service")`: `app/palette.rs:1171`, `app/settings_ui.rs:1298`
- **제안**: `ok_head`, `parse_hit`, `parse_limit`, `service::run_elevated(hwnd, uninstall)`

### 34. 시간 표시와 검색어 해석 — 약 24줄 · 위험 낮음

- **위치**
  - [listing.rs:360 `format_time`](../src/listing.rs#L360)(Windows)이 같은 파일 `:410 local_time`의 Win32 호출을 다시 쓴다. Windows가 아닌 판(`:377`)은 이미 `local_time`을 거친다.
  - [index.rs:302 `Query::parse`](../src/index.rs#L302)와 `:319 parse_posix`는 단어 정리 방식과 구분자만 다르다.
- **제안**
  - `format_time`은 `local_time`을 쓰는 하나의 판으로 합친다.
  - `Query::parse_with(q, posix)`를 만든다.

### 35. 한글 처리와 글자 맞춤 — 약 25줄 · 위험 낮음

- **위치**
  - "조합 + 소문자" 접기: `pane.rs:303 loose_key`가 있는데 다시 썼다.
    - `pane.rs:435`, `:441`
    - `ui/start.rs:179`
    - `ui/commands.rs:92`, `:136`
    - `index.rs:323`
  - 초성 번호 `(c - 0xAC00) / 588`: `group.rs:197`, `ui/commands.rs:74`. 기준 상수는 `hangul.rs`에 비공개로 있다.
  - 말줄임 이진 탐색: `typo.rs:179`, `:198`
  - 테스트용 자모 분해: `hangul.rs:63`, `typo.rs:403`
- **제안**
  - `hangul::fold(s)`
  - `hangul::initial_index(c)`
  - `typo::last_fitting(lo, hi, fits)`
  - 테스트용 `hangul::decompose`

### 36. 이미 있는 함수를 다시 만든 작은 곳들 — 약 15줄 · 위험 낮음~중간

- [ui/paint.rs:305 `mix`](../src/ui/paint.rs#L305)는 [palette.rs:234 `mix`](../src/palette.rs#L234)를 다시 만들었다.
  - 차이: 이쪽은 알파도 섞고, `palette`판은 항상 불투명(알파 1.0)이다.
  - 테마 색이 모두 불투명한지 확인한 뒤 바꾸기(미검증).
- `app.rs:817 blocked_name_char`는 `util::invalid_name_char`와 같은 일을 한다.
  - 차이: `util`판은 제어 문자도 막는다.
- `util.rs:124`와 `fileops.rs:22`가 "이름에는 {c} 문자를 쓸 수 없어요" 문구를 각각 만든다.
- `service.rs:614 same_file`과 `defaultfm.rs:83 same_path`
  - 차이: 대소문자 비교 방식이 다르다.
- `LOCALAPPDATA\Sakadu` 경로를 세 곳에서 따로 만든다: `stall.rs:88`, `page.rs:41`, `defaultfm.rs:79`.
  - 제안: `util::local_dir()`를 만든다.
- `listing.rs:189`의 `encode_utf16().chain(Some(0))`는 `util::wide`로 바꿀 수 있다.
  - `listing.rs:180`은 `from_wide`와 거의 같지만, 끝을 못 찾을 때 0을 쓰는 점이 다르다.
- `favorites::natural`(`favorites.rs:382`)은 일반 문자열 자연 정렬인데 `query.rs:106`에서 가져다 쓴다.
  - 제안: 성격상 `natural.rs`로 옮긴다.

### 37. Windows 전용 자잘한 반복 — 약 20줄 · 위험 낮음

- `const DRIVE_FIXED: u32 = 3`이 세 번 정의돼 있다: `folders.rs:27`, `origin.rs:8`, `index.rs:645`.
- NTFS 확인(`GetVolumeInformationW`)이 반복된다: `folders.rs:161`, `index.rs:691`.
- 창 없는 낮은 우선순위 자식 프로세스 설정이 같다: `thumbs.rs:440`, `office.rs:275`.
- SDDL → 보안 속성 변환: `service.rs:357`, `main.rs:451`.
- `RegisterClipboardFormatW("Preferred DropEffect")`가 세 번 나온다: `shell.rs:1294`, `:1374`, `:1383`.
- 셸 항목 열거 루프가 같다: `shell.rs:1098`, `archive.rs:52`.
  - `archive.rs:41`에 이미 헬퍼가 있는데 `:51`은 쓰지 않는다.

### 38. 테스트 코드의 가짜 그리기 판 — 약 20줄 · 위험 낮음

- **위치**: `struct Rec` + `impl Canvas for Rec`가 두 곳에 있다.
  - [ui/paint.rs:699](../src/ui/paint.rs#L699)
  - `ui/rail.rs:326`
- **제안**: `#[cfg(test)] mod test_canvas` 하나로 모은다.
- **주의**: 글자 폭 측정이 다르다. paint 쪽은 글자당 7, rail 쪽은 0이다.

### 39. 탭·탐색 자잘한 반복 — 약 20줄 · 위험 낮음

- 탭을 지운 뒤 활성 위치 보정이 두 번 나온다: `tabs.rs:45`, `:95`.
- "새 탭으로 열거나 지금 탭에서 이동"이 네 곳에 있다.
  - `nav.rs:88`
  - `start.rs:111`
  - `edits.rs:540`, `:560`
  - 제안: `App::open_loc(..)`
- [app/sidebar.rs:1194](../src/app/sidebar.rs#L1194)는 같은 파일의 `:693 side_open`을 다시 썼다.
- 순환 이동 `(a + n - 1) % n`이 다섯 곳에 있다.
  - `tabs.rs:122`, `:169`
  - `view_menu.rs:169`
  - `commands.rs:177`
  - `ui/menu.rs:241`
- 정렬·묶음 메뉴 표가 쌍둥이다: `modal.rs:206~264`.
- 작업 공간 메뉴가 세 가지 다른 메뉴 API로 만들어져 있다: `ws_rail.rs:100`, `:117`, `ws_drop.rs:107`.
  - 위험 중간: 순번 기반 명령 번호를 옮겨야 한다.

### 40. 같은 값이 두 이름으로 — 줄 수 효과 거의 없음 · 위험 없음

- 글리프 상수가 기존 것과 겹친다.
  - `ui/commands.rs:23 G_RUN`은 `glyph::G_CHEVRON`과 같다.
  - `:24 G_WORKSPACE`는 `G_LIST`와 같다.
  - `ui.rs:59 G_CHEVRON_DOWN`은 `:65 G_SORT_DOWN`과 같다.
- 흰색 `Color{1,1,1,1}`을 일곱 곳에서 직접 적는다.
  - 제안: `theme::WHITE` 상수를 만든다.
- `R::new(0.0, 0.0, 0.0, 0.0)`이 여섯 번 나온다.
  - `R`이 이미 `Default`를 지원하므로 `R::default()`로 바꿀 수 있다.
- 칸 중심 `(r.l + r.r) / 2.0`이 약 37번 나온다.
  - 제안: `draw.rs`에 `R::cx()`, `R::cy()`를 둔다. 맥과 같이 쓸 수 있다.
- 구분선 색 `if hc { border } else { alpha(text, 0.07 또는 0.08) }`이 여섯 곳에 있다.
  - 제안: `ui::divider(t)`
  - 주의: 알파 값이 0.07과 0.08로 갈려 있어 하나로 정해야 한다.
- 작업 공간 색 목록 `workspaces.rs:20 COLORS`가 `palette.rs:216 ACCENTS`와 따로 관리된다.

---

## 바로 손대기 좋은 상위 5개 (추천)

효과에 비해 위험이 낮고, 동작이 바뀌지 않는 것만 골랐다. 1→5 순서로 하나씩 커밋하면 된다.

1. **`app.rs`의 `post`를 지우고 `shell::post_box` 쓰기 → 이어서 `spawn_post` 헬퍼** (2번 후보)
   - 글자까지 같은 함수부터 지우는 것이라 제일 안전하다.
   - 스레드 생성 묶기까지 하면 약 45줄이 줄어든다.
2. **타이머 래퍼 `set_timer`/`kill_timer`** (3번 후보)
   - 80곳 넘게 쓰는 3줄짜리 블록이 1줄이 된다. 약 40줄.
   - 동작 차이가 전혀 없다.
3. **핸들 가드 하나로(`OwnedHandle`)** (4번 후보)
   - 다섯 벌의 똑같은 구조체가 하나가 된다.
   - 손으로 `CloseHandle`하는 곳의 새는 위험도 줄어든다.
4. **공통 lib 순수 함수 정리: 날짜 계산(14) + 바이트 읽기·UTF-16LE(13)**
   - 이미 테스트가 있어 `cargo test`만으로 검증된다.
   - 약 45줄.
5. **좌표 변환(7) + 입력 상자 헬퍼(8)**
   - `edit_has_selection` → `edit_sel` 같은 "다시 만든 곳"도 함께 없어진다.
   - 약 60줄.

그다음 후보는 다음과 같다. 위험이 '중간'이라 규칙을 먼저 정해야 한다.

- **설정 파일 공통화(1)**: `keys`·`folders`의 원본 보존 정책을 먼저 정한다.
- **카드 그리기(5)**: 화면을 눈으로 확인해야 한다.
- **확장자 규칙 통일(6)**: `.gitignore` 같은 점 파일 처리를 먼저 정한다.

## 범위 밖에서 발견한 문제 (고치지 않음, 보고만)

- **[확인함] 보안 설명자 메모리 누수**
  - [service.rs:357 `pipe_security`](../src/service.rs#L357)는 `ConvertStringSecurityDescriptorToSecurityDescriptorW`로 받은 메모리를 `LocalFree`하지 않는다.
  - 검색 통로를 만들 때마다 조금씩 샌다.
  - `main.rs:457`은 같은 경우에 `LocalFree`를 한다.
- **[확인함] `folders.rs`가 `util::config_dir()` 대신 `APPDATA`를 직접 읽는다** (1번 후보에 포함)
  - Windows에서는 결과 경로가 같다.
- **[미검증] `keys.txt`, `search-folders.txt`를 원본 보존 없이 덮어쓸 수 있다**
  - 두 파일은 머리글이 맞지 않으면 기본값으로 시작하고, 원본을 옆에 남기지 않는다.
  - 그래서 다음 저장 때 사용자 파일이 덮어써질 수 있다.
  - 의도인지 확인이 필요하다.
- **[미검증] 즐겨찾기·고정 이름 바꾸기에서 긴 이름이 스크롤된 채 보일 수 있다**
  - 즐겨찾기·고정 이름 바꾸기는 글자를 넣은 **뒤에** 입력 상자를 배치한다.
  - 작업 공간 이름 바꾸기 주석은 그 순서면 좁은 상자에서 글자가 스크롤된 채 보인다고 설명한다.

## 조사 방법과 한계

- 대상 85개 파일을 다섯 묶음으로 나눠 모든 줄을 읽었다.
- 찾은 모양마다 `src/` 전체(맥·office 제외)를 검색해 다른 복사본을 모았다.
- 줄 수가 큰 후보는 직접 열어 다시 확인했다.
  - 1, 2, 3, 4, 5, 6, 8, 10, 12, 13, 14, 19, 20, 36번과 범위 밖 누수 항목
- 코드는 고치지 않았고, 빌드·테스트도 돌리지 않았다. 따라서 줄 수 추정과 위험도는 읽기 기반 판단이다.
- 줄 번호는 `402e2de` 기준이라 코드가 바뀌면 어긋날 수 있다.
