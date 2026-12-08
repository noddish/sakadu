# 사카두 작업 규칙

## 저장소

- GitHub `noddish/sakadu`는 **공개 저장소**다. push와 PR은 올리기 전에 사용자에게 묻는다.
- Windows 앱은 `src/`(Rust, Win32)에 있다. 공통 코드 `src/lib.rs`는 다른 OS에서도 빌드·테스트된다.
- Windows 디자인 값: `docs/design-rules.md`, `docs/sakadu-style-sheet.md`.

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

### 남은 일

- 실제 맥 앱 만들기.
- 시안을 GitHub에 올릴지(push/PR)는 사용자가 아직 정하지 않았다.
