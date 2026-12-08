# 사카두 작업 규칙

## 저장소

- GitHub `noddish/sakadu`는 **공개 저장소**다. push와 PR은 올리기 전에 사용자에게 묻는다.
- Windows 앱은 `src/`(Rust, Win32)에 있다. 공통 코드 `src/lib.rs`는 다른 OS에서도 빌드·테스트된다.
- Windows 디자인 값: `docs/design-rules.md`, `docs/sakadu-style-sheet.md`.
- 새 맥 앱은 `mac-app/`(Swift 화면 + Rust 연결부)에 있다. 빌드·확인은 `mac-app/README.md`.
- `src/mac/`은 예전 Rust 맥 시제품이다. 새 맥 앱에 화면 코드는 쓰지 않는다 (아래 Decisions).
- 맥 전용 공용 엔진: 검색 색인 `src/search.rs`(+ `src/search/`), 디스크 목록 `src/disks.rs`, 폴더 감시 `src/watch.rs`, 파일 작업 `src/jobs.rs`(+ 창구 `src/jobs/desk.rs`), 압축 파일 읽기 `src/archive_mac.rs`. 새 맥 앱과 예전 시제품이 함께 쓴다.

## Decisions

### 2026-12-08 맥 화면 시안 확정 (`design/mac-ui` 브랜치, 아직 push 안 함)

- 맥 버전은 새로 만든다. `feat/mac-swift` 브랜치와 작업 폴더에 추적 안 된 채 남은 `macos/`는 쓰지 않는다 (사용자 결정).
- 실제 앱은 **SwiftUI/AppKit 화면 + 기존 Rust 공용 코드(`src/lib.rs`)**로 만든다.
- 화면은 `design/mac-prototype/` HTML 시안에서 정했다.
  - 정한 조합: `design/mac-prototype/README.md`의 "정한 조합" 표
  - 디자인 값의 단일 출처: `design/mac-prototype/tokens.js`
  - 여는 법: 같은 README의 "여는 법"
- UI 규칙
  - 컨트롤 안에 설명 글자를 넣지 않는다. 뜻은 아이콘, 자리, 이름표(툴팁)로 전한다.
  - 다른 제품의 모습을 베끼지 않는다. 아이디어만 가져와 사카두 방식(맥답게, 얇고 조용하게)으로 다시 그린다.
- 미리 보기: 오른쪽 미리 보기 창, 참고 파일 고정, `⌘I` 정보 가져오기는 두지 않는다. 옆 칸 미리 보기 카드와 `Space` 훑어보기(시스템 Quick Look)로 본다.
- `.claude/`(시안 서버 설정)는 커밋하지 않는다.

### 2026-12-08 맥 앱 구조 확정 (`claude/mac-app-80dfad` 브랜치, 아직 push 안 함)

- 구조: **Swift 화면 + 얇은 C 연결부 + Rust 공용 코드** (사용자 선택. 비교한 안: UniFFI 자동 생성, Rust만으로 `src/mac` 잇기).
  - 화면: Swift, AppKit 중심 (목록 성능·도구 막대·메뉴·Quick Look). 설정 창처럼 단순한 화면은 SwiftUI를 써도 된다.
  - 연결부: `mac-app/bridge` 크레이트(`sakadu-bridge`, 정적 라이브러리)와 머리 파일 `mac-app/Sources/SakaduBridge/include/sakadu_bridge.h`를 손으로 짝 맞춘다. 생성 도구는 쓰지 않는다.
  - 연결부는 규칙을 새로 두지 않는다. 판단·저장 형식은 `src/lib.rs`에 두고, 화면 모양은 Swift에 둔다.
  - 큰 목록은 Rust 메모리에 둔 채 빌려 읽는다 (복사하지 않는다).
- 예전 Rust 맥 시제품(`src/mac/`)은 **화면 없는 엔진만 공용 Rust로 옮겨 다시 쓴다** (사용자 선택): 검색 색인·FSEvents, kqueue 폴더 감시, libarchive 압축 읽기, 파일 작업 실행. 화면 코드는 쓰지 않는다. `src/mac/`를 지우는 일은 사용자에게 묻고 한다.
- 빌드: SwiftPM(`mac-app/Package.swift`) + `mac-app/scripts/build.sh`. Xcode 프로젝트 파일은 두지 않는다. 따로 설치할 도구 없음.
- 저장소 Cargo.toml에 작업 공간(`[workspace]`)을 두어 연결부 크레이트를 넣었다. 뿌리에서 그냥 `cargo build`·`cargo test`를 하면 예전처럼 `sakadu`만 빌드된다.
- 연결부는 `staticlib`만 만든다: `rlib`을 같이 만들면 release(LTO)에서 맥 링커가 읽지 못하는 비트코드가 섞인다.
- 최소 macOS 14 (기본값으로 둔 것. 바꿔도 된다). 번들 id는 예전 시제품과 같은 `io.github.noddish.sakadu` (뒤를 잇는다).
- 선택 색은 맥 시스템 색(`selectedContentBackgroundColor`)을 쓴다: 기본값이 tokens의 selFill과 같고 사용자의 강조 색을 따른다.
- 확인: 앱의 `--selftest`(실제 창에서 동작 시험), `--snapshot`(창 그림). `--snapshot`은 앱이 스스로 그려서 사이드바 유리 효과와 창 테두리는 실제와 다르다.
  - 화면 녹화 권한은 2026-12-08에 받았다. `--snapshot … --real`이 실제 창을 찍는다. 맥이 잠겨 있으면 찍히지 않는다 (Stage Manager 미리 보기만 남는다).
- 실행 파일에 실제 SDK 판이 찍혀야 맥이 새 모습(떠 있는 유리 사이드바)을 켠다. swift build의 새 빌드 엔진이 최소 판(14.0)을 찍는 문제가 있어, `build.sh`가 `SAKADU_SDK_PATH`를 넘기고(Package.swift `sdkLink`) 찍힌 판을 확인한다.
- 홈 폴더는 계정 이름 대신 "홈"으로 보인다 (시안). 위치 글은 경로 막대와 같은 마디를 ` › `로 잇는다: `홈 › 문서 › 업무` (`Fmt.displayPath`).
- 사이드바 목록은 `.plain` 꼴이다: `.sourceList`는 구역 머리 위에 13pt를 몰래 더 띄워 시안 간격과 어긋난다. 유리 바탕은 분할 창 사이드바가 그린다.

### 2026-12-08 맥 앱 찾기 (`claude/mac-app-80dfad` 브랜치, 아직 push 안 함)

- 예전 시제품의 검색 색인(폴더 훑기 + FSEvents)을 **복사하지 않고 공용 코드로 옮겼다**: `src/mac/search*` → `src/search.rs`, `src/search/`. 디스크 목록(`mounts`, `on_network`)은 `src/disks.rs`. 예전 시제품도 옮긴 것을 쓴다 (`sakadu::search`).
  - 공용 코드의 맥 의존성: `libc`, `dispatch2`가 맥에서 늘 쓰는 의존성이 됐다 (원래 받던 것이라 새로 받는 것은 없다). FSEvents 경로 목록은 Foundation 대신 CoreFoundation으로 만든다.
  - 앱의 색인 설정(범위, 다시 훑는 간격)은 `search::app_options` 한 곳에 둔다. 결과 이름의 굵게 보일 곳은 `query::name_marks`.
- 화면은 시안대로: `⌘F`·돋보기 → 도구 막대 입력 칸, 결과는 사이드바 자리. `Return`은 칸에서 열기(파일은 그 폴더에서 고르기), `⌘Return`·두 번 누르기는 파일 자체 열기.
- 입력 칸에 설명 글자(시스템의 "검색" 포함)를 넣지 않는다. 안내 글은 결과 자리에만 둔다. 초성 검색은 색인이 하지 않아 안내에서 뺐다 (`⌘K` 명령 메뉴의 일).
- 언제 훑나: 처음 `⌘F`를 누를 때. 그때 `search.txt`에 `on=1`을 적어, 다음 실행부터는 시작할 때 미리 훑는다 (예전 시제품의 "검색 켜기"와 같은 값). 끄는 곳은 설정 창을 만들 때 둔다.
- 확인: `--selftest`에 찾기 15개(임시 폴더만 훑는다: 홈을 훑으면 권한 창이 뜬다), `--snapshot … --search 검색어`.

### 2026-12-08 맥 앱 폴더 감시·파일 작업 (`claude/mac-app-80dfad` 브랜치, 아직 push 안 함)

- 예전 시제품의 엔진을 **복사하지 않고 공용 코드로 옮겼다**: 폴더 감시 `src/mac/watch.rs` → `src/watch.rs`, 파일 작업 실행 `src/mac/fileops.rs` → `src/jobs.rs`.
  예전 시제품은 옮긴 것을 쓰고, 압축 파일에서 꺼내기만 제 엔진(`src/mac/archive.rs`)으로 한다 (`src/mac/fileops.rs`는 얇은 감싸개).
- 공용 코드의 맥 의존성: `objc2`, `objc2-foundation`이 맥에서 늘 쓰는 의존성이 됐다 (휴지통으로 보내기·복사, NSFileManager. 원래 받던 것이라 새로 받는 것은 없다).
- 알림 문구·고를 이름·되돌리기 기록은 공용 창구 `sakadu::jobs::desk::Desk`가 정한다 (예전 시제품 `on_op_done`·`finish_batch`와 같은 말). 화면은 뒷줄 하나에서 하나씩 부른다.
  예전 시제품은 아직 제 처리(`src/mac/app.rs`)를 쓴다: 공용 창구로 바꾸는 것은 남은 일.
- 시험 장치: `jobs::testing::enable()`을 켜면 휴지통 대신 임시 폴더 안의 가짜 휴지통으로 보내고, 임시 폴더 밖을 건드리려 하면 멈춘다.
  공용 코드의 시험에서는 늘 켜져 있고, 예전 시제품의 시험(감싸개)과 앱의 `--selftest`(`sakadu_jobs_testing`)가 켠다. 앱 시험은 사용자 클립보드 대신 따로 둔 클립보드를 쓴다.
- 감시: 모든 칸의 모든 탭이 연 폴더를 본다. 읽기 전에 그 폴더의 감시가 걸리기를 기다린다 (`sakadu_watch_wait`). 이름을 고치는 동안 바뀌면 끝난 뒤에 읽는다.
- 단축키: 새 폴더 `⇧⌘N`, 이름 바꾸기 `Return` (Finder와 같다), 휴지통 `⌘⌫`, 복사 `⌘C`, 붙여넣기 `⌘V`, 여기로 옮기기 `⌥⌘V`, 되돌리기 `⌘Z`.
  `⌘X` 오려두기는 두지 않았다 (Finder처럼 `⌥⌘V`로 옮긴다).
- 탭 줄: 첫 탭을 칸 왼쪽·위 끝에 붙였다 (사용자 결정: 시안의 탭 옆·위 회색 띠가 거슬린다).

### 2026-12-08 맥 앱 압축 파일 (`claude/mac-app-80dfad` 브랜치, 아직 push 안 함)

- 예전 시제품의 압축 파일 엔진(libarchive)을 **복사하지 않고 공용 코드로 옮겼다**: `src/mac/archive.rs` → `src/archive_mac.rs`. 예전 시제품은 옮긴 것을 쓴다.
  파일 작업 엔진의 꺼내기(`Job::Extract`)도 공용 코드에서 한다. 이름·경로 규칙은 Windows와 함께 쓰는 `src/archive_path.rs`.
- 폴더 읽기는 `archive_mac::list_dir` 한 곳이 가른다: 경로가 압축 파일 자체나 그 안이면 압축 파일에서, 아니면 디스크에서.
- 알림 문구(읽기만 해요, 꺼내는 중, 훑어볼 수 없어요)는 공용 코드 `archive_mac`에 두고 앱과 예전 시제품이 같이 쓴다.
- 화면: 압축 파일을 열면(두 번 누르기, `⌘↓`) 폴더처럼 들어간다. 안은 읽기만 한다. 안의 파일 열기와 `⌘C`는 임시 폴더(`$TMPDIR/Sakadu/archive-…`)에 꺼낸 뒤에 한다. `Space` 훑어보기는 막고 알린다.
  - 새 폴더·이름 바꾸기·휴지통·붙여넣기 메뉴는 압축 파일 안에서도 **켜 둔다**: 누르면 "읽기만 해요"라고 알린다 (꺼 두면 단축키를 눌러도 아무 말이 없어서. 예전 시제품과 같다).
  - 압축 파일 안의 경로는 폴더 감시에서 뺀다 (디스크의 폴더가 아니다. 예전 시제품·Windows와 같다).
- 꺼내는 곳은 실제 경로(`/private/var/…`)로 돌려준다: 시험 보호 장치(임시 폴더 밖이면 멈춤)가 `/var/…`를 밖으로 보아 멈췄다.
- 확인: `--selftest`에 압축 시험 12개 (임시 폴더에 맥의 `ditto`로 zip을 만든다). 맥이 잠겨 있으면 훑어보기 판이 닫히지 않아 "Space 막기"는 건너뛴다.
  `--snapshot … --open 경로`로 압축 파일 안을 연 모습을 찍는다.

### 2026-12-08 맥 앱 검토 반영 (`claude/mac-app-80dfad` 브랜치, 아직 push 안 함)

검토 문서(`.claude/review/mac-app-review-2026-12-08.md`, 커밋하지 않는다)의 다섯 묶음을 고쳤다.

- 도구 막대는 **맥의 시스템 단추**를 쓴다 (사용자 결정. 시안의 손수 그린 단추·어두운 이름표를 대신한다): 뒤로·앞으로 묶음, 화면 나누기 메뉴, 찾기.
  이름표는 시스템 이름표(`뒤로  ⌘[`), 사용자 편집을 켰다 (`allowsUserCustomization`, 자리 저장). 찾기 칸에 안내 글자는 여전히 넣지 않는다.
- 칸 옮기기: 메뉴 `⌥⌘→`·`⌥⌘←`와 목록의 `Tab`·`⇧Tab` 둘 다 (사용자 결정). 탭은 `⌃Tab`·`⌃⇧Tab`. `⌃1`~`⌃9` 작업 공간은 그대로 둔다.
- 닫기: `⌘W`는 탭 → 칸 → 창 순서로 닫는다. 창 닫기는 `⇧⌘W`. 탭이 하나면 ×를 그리지 않는다.
- 지금 칸 표시: 지금 칸의 지금 탭 위에 강조 색 2pt 줄, 다른 칸은 한 단 가라앉은 바탕. 선택은 이어진 줄끼리 한 덩어리로 둥글린다.
- 작업 공간을 바꾸면 탭을 **앱이 켜 있는 동안만** 기억한다 (사용자 결정). 디스크 저장은 작업 공간 저장을 만들 때 한다.
- 손쉬운 사용: 손수 그린 탭·경로 조각·닫기 단추는 `PressElement`(누를 수 있는 요소)로 알린다. 사이드바는 줄을 고르고 `Return`·`Space`로 연다.
  대비 높이기 값은 `Tokens`의 `hc:`에 둔다. `faint` 색은 글자에 쓰지 않는다.
- 말: 폴더를 읽지 못한 까닭은 공용 코드 `listing::explain`이 사람 말로 바꾼다. `list_dir`의 원문(`(os error N)`)은 그대로 둔다: 예전 시제품의 `dir_gone`이 그 꼴에 기댄다.
  날짜는 "오늘 오후 2:32"·"어제 …" 꼴, 구역 이름은 "즐겨찾기", 고정한 곳 구역은 비면 숨긴다.
- 되돌리기 메뉴는 무엇을 되돌리는지 적는다 (`Desk::undo_name` → "이름 바꾸기 실행 취소"). 다시 실행(`⇧⌘Z`)은 공용 창구에 없어 두지 않았다 (남은 일).
  실패 알림은 저절로 사라지지 않고 눌러서 닫는다 (`Outcome.failed`).
- 우클릭 메뉴(목록·아이콘·사이드바)와 끌어 놓기를 넣었다. 끌어 놓기 규칙은 `FileDesk.dropPlan` 한 곳: 같은 디스크면 옮기기, 다른 디스크면 복사, `⌥`는 늘 복사 (맥 관례).
  압축 파일 안으로는 놓지 못한다.
- 설정 창 `⌘,` (SwiftUI): 지금은 "앱을 켤 때 파일 이름 모아 두기" 하나. `search.txt`의 `on=`을 적는다 (`Setting::set_on`).
  `⌘F`는 **설정 파일이 아직 없을 때만** 켠다 (`Setting::remember_first_use`): 설정 창에서 끈 것을 다시 켜지 않는다.
- 확인: `--selftest` 115개. 메뉴 단축키는 맥이 잠겨 있으면 키로 누를 수 없어, 메뉴 항목을 찾아 그 동작을 창에 보낸다.
  대비 높이기 시험은 맥 설정에서 켜져 있을 때만 돈다. 설정 창 시험은 가짜 저장 길을 써서 사용자의 `search.txt`를 건드리지 않는다.
- 직접 해 보지 못한 것: VoiceOver·전체 키보드 접근, 실제 마우스 끌기, 실제 디스크 꺼내기, 대비 높이기 모습.

### 남은 일

- 맥 앱 다음 단계: `mac-app/README.md`의 "다음 단계" (파일 작업 더하기, 작업 공간 저장 …).
- 다시 실행 `⇧⌘Z`: 공용 창구(`src/jobs/desk.rs`)에 다시 실행 기록을 두어야 한다.
- 시안과 맥 앱을 GitHub에 올릴지(push/PR)는 사용자가 아직 정하지 않았다.
