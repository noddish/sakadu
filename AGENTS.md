# 사카두 작업 규칙

## 저장소

- GitHub `noddish/sakadu`는 **공개 저장소**다. push와 PR은 올리기 전에 사용자에게 묻는다.
- Windows 앱은 `src/`(Rust, Win32)에 있다. 공통 코드 `src/lib.rs`는 다른 OS에서도 빌드·테스트된다.
- Windows 디자인 값: `docs/design-rules.md`, `docs/sakadu-style-sheet.md`.
- 새 맥 앱은 `mac-app/`(Swift 화면 + Rust 연결부)에 있다. 빌드·확인은 `mac-app/README.md`.
- `src/mac/`은 예전 Rust 맥 시제품이다. 새 맥 앱에 화면 코드는 쓰지 않는다 (아래 Decisions).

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
- 확인: 앱의 `--selftest`(실제 창에서 동작 시험), `--snapshot`(창 그림). 이 Mac의 Claude 세션에는 화면 녹화 권한이 없어 창 그림은 앱이 스스로 그린다 (사이드바 유리 효과는 실제와 조금 다르다).

### 남은 일

- 맥 앱 다음 단계: `mac-app/README.md`의 "다음 단계" (찾기 색인 옮기기부터).
- 시안과 맥 앱을 GitHub에 올릴지(push/PR)는 사용자가 아직 정하지 않았다.
