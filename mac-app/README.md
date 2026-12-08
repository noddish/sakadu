# 사카두 맥 앱

맥 버전 사카두. 화면은 Swift(AppKit)로 새로 만들고, 속 기능은 Windows판과 같은 Rust 공용 코드(`src/lib.rs`)를 쓴다.
화면 모습은 `design/mac-prototype/`의 시안에서 정한 조합을 따른다 (값의 단일 출처: `design/mac-prototype/tokens.js`).

## 구조

```
Swift 화면 (mac-app/Sources/Sakadu)      AppKit: 창, 사이드바, 칸·탭, 목록, 메뉴, Quick Look
        │  C 함수 호출 (sakadu_bridge.h)
Rust 연결부 (mac-app/bridge)             얇은 C 연결부. 규칙을 새로 두지 않고 잇기만 한다
        │
Rust 공용 코드 (src/lib.rs)              폴더 읽기·정렬, 작업 공간·즐겨찾기 저장 형식, 검색어 규칙 …
                                         맥 전용 엔진: 검색 색인(src/search.rs), 디스크 목록(src/disks.rs),
                                         폴더 감시(src/watch.rs), 파일 작업(src/jobs.rs, 창구 src/jobs/desk.rs),
                                         압축 파일 읽기(src/archive_mac.rs)
```

- 폴더 항목은 Rust 메모리에 둔 채 Swift가 보이는 줄만 빌려 읽는다 (큰 폴더도 복사하지 않는다).
- 설정 파일은 Windows판·예전 맥 시제품과 같은 곳을 읽는다: `~/Library/Application Support/Sakadu/` (지금은 읽기만 한다).

| 파일 | 하는 일 |
|---|---|
| `Package.swift` | Swift 패키지. Rust 정적 라이브러리(`target/<프로필>/libsakadu_bridge.a`)를 붙인다 |
| `bridge/` | Rust 연결부 크레이트(`sakadu-bridge`). 저장소 Cargo 작업 공간에 들어 있다 |
| `Sources/SakaduBridge/include/sakadu_bridge.h` | C 머리 파일. `bridge/src/lib.rs`와 짝을 맞춘다 |
| `Sources/Sakadu/Tokens.swift` | 디자인 값 (tokens.js를 옮김) |
| `Sources/Sakadu/Core.swift` | Rust 연결부를 부르는 유일한 곳 |
| `Sources/Sakadu/MainWindow.swift` | 창, 도구 막대, 화면 나누기 |
| `Sources/Sakadu/Sidebar.swift` | 작업 공간 메뉴와 사이드바 구역 |
| `Sources/Sakadu/Pane.swift` | 칸 하나: 이어진 탭, 목록, 경로 막대, 보기 조절바, 훑어보기 |
| `Sources/Sakadu/Search.swift` | 찾기: 도구 막대 입력 칸, 사이드바 자리의 결과, Rust 색인과 잇기 |
| `Sources/Sakadu/FileOps.swift` | 파일 작업: 창구(Rust)와 잇기, 이름 고치기 칸, 알림, 클립보드 |
| `Sources/Sakadu/App.swift` | 시작, 메뉴 막대, 확인용 `--snapshot`·`--selftest` |
| `Info.plist` | 앱 묶음 정보 (판 번호는 Cargo.toml에서 넣는다) |
| `scripts/build.sh` | Rust → Swift → `Sakadu.app` 묶기, 애드혹 서명 |

## 빌드와 실행

필요한 것: Xcode 27 이상(Swift 6.2 이상), rustup의 `aarch64-apple-darwin`. 따로 설치할 도구는 없다.

```bash
mac-app/scripts/build.sh debug --open
```

- 결과: `target/mac-app/debug/Sakadu.app` (`release`면 `target/mac-app/release/`)
- 최소 macOS: 14

## 확인

```bash
target/mac-app/debug/Sakadu.app/Contents/MacOS/Sakadu --selftest
```

실제 창에서 이동·탭·정렬·아이콘 보기·Space 훑어보기·화면 나누기·폴더 감시·파일 작업·압축 파일·찾기를 해 보고 결과를 찍는다.
파일 작업 시험은 임시 폴더에서만 하고, 진짜 휴지통 대신 가짜 휴지통, 사용자 클립보드 대신 따로 둔 클립보드를 쓴다.
압축 파일 시험은 임시 폴더에 맥의 `ditto`로 zip을 만들고, 파일을 앱으로 여는 대신 열려던 것만 적는다.

```bash
target/mac-app/debug/Sakadu.app/Contents/MacOS/Sakadu --snapshot shot.png --layout 2 --stop 3 --dark --select
```

창을 PNG로 그리고 끝낸다 (화면 녹화 권한 없이). 사이드바 유리 효과는 실제 화면과 조금 다르게 나온다.
`--real`을 더하면 화면에 실제로 보이는 창을 찍는다 (화면 녹화 권한이 있고 맥이 잠기지 않았을 때). 유리 효과까지 실제와 같다.

```bash
target/mac-app/debug/Sakadu.app/Contents/MacOS/Sakadu --snapshot find.png --search "2026"
```

찾기를 연 모습. 임시 폴더에 시험 파일을 만들어 그 폴더만 훑는다 (`--search-root 폴더`로 바꿀 수 있다. 빈 검색어면 안내 글).
`--rename`은 첫 줄의 이름 고치기 칸을, `--note 말`은 알림을 띄운 모습이다. `--open 경로`는 그 폴더(압축 파일 안도)를 연 모습이다.

## 지금 되는 것 (첫 단계)

- A안 뼈대: 사이드바 맨 위 작업 공간 메뉴(`⌃1`~`⌃9`), 고정한 곳·즐겨찾기·위치 구역
- 도구 막대: 아이콘만, 올리면 둥근 바탕과 어두운 이름표(이름 + 단축키). 뒤로·앞으로, 화면 나누기, 찾기(돋보기 → 그 자리에서 입력 칸)
- 칸: 이어진 탭(`⌘T`·`⌘W`), 목록 24pt 줄, 열 머리로 정렬, 아래 경로 막대와 보기 단추
- 보기: 간단히·목록·아이콘 56/80/112/144 (`⌘1`·`⌘2`·`⌘3`, `⌘−`·`⌘+`, 조절바)
- 화면 나누기 1·2·3·4칸 (`⌥⌘1`~`⌥⌘5`), 지금 칸만 파란 선택
- `Space` 훑어보기 (시스템 Quick Look), 열기 `⌘↓`·`⌘O`·두 번 누르기, 위 폴더 `⌘↑`, 숨김 파일 `⇧⌘.`

## 찾기

- `⌘F`나 돋보기: 도구 막대에서 입력 칸이 펼쳐지고, 결과는 사이드바 자리에 남는다 (작업 공간 메뉴는 그대로)
- 치는 대로 찾는다. 검색어 규칙은 Windows판과 같다: 띄어 쓰면 모두 포함, `|`는 또는, `/`가 든 낱말은 경로에서. 맞은 글자는 굵게
- `↑`·`↓`로 고르고 `Return`이면 지금 칸에서 연다 (폴더는 들어가고, 파일은 그 폴더에서 고른다). `⌘Return`·두 번 누르기는 파일 자체를 연다
- `Esc`: 글자를 지우고, 빈 칸에서 한 번 더 누르면 닫는다. 결과를 둔 채 칸에서 일할 수 있다
- 색인: 홈·응용 프로그램(설정 `search.txt`에서 더한 폴더, iCloud Drive)의 이름만 메모리에 둔다. 디스크에 저장하지 않고, 맥의 변경 기록(FSEvents)으로 최신으로 둔다
- 처음 `⌘F`를 누를 때 훑기 시작하고, 그 뒤로는 앱을 켤 때 미리 훑는다 (`search.txt`에 `on=1`로 적는다. 예전 맥 시제품과 같은 파일)
- 데스크탑·문서·다운로드는 맨 나중에 하나씩 읽는다: 맥이 접근을 물으면 그동안에도 다른 곳은 찾을 수 있다

## 폴더 감시와 파일 작업

- 탭에 열린 폴더 바로 안에 항목이 생기거나 없어지거나 이름이 바뀌면 목록이 저절로 다시 읽힌다 (kqueue). 숨은 탭은 고를 때 읽는다.
  하위 폴더 안의 일과 파일 내용만 바뀐 것은 따라가지 않는다 (`⌘R` 다시 읽기)
- 새 폴더 `⇧⌘N` (만들고 바로 이름 고치기), 이름 바꾸기 `Return` (파일은 확장자 앞까지 골라 둔다. `Esc`는 그만두기),
  휴지통으로 이동 `⌘⌫`, 복사 `⌘C`, 붙여넣기 `⌘V`, 여기로 옮기기 `⌥⌘V`, 되돌리기 `⌘Z`
- 덮어쓰지 않는다: 같은 이름이 있으면 번호를 붙인다 (`사진 2`). 지우기는 휴지통으로만 보낸다
- 실행 직전에 목록에서 본 그 항목인지(파일 번호) 다시 본다. 다른 디스크로 옮기면 복사하고 견줘 본 뒤 원본을 휴지통으로 보낸다
- 결과는 칸 아래쪽 알림으로 알린다. 알림 문구와 되돌리기 규칙은 공용 창구(`src/jobs/desk.rs`)가 정한다 (예전 맥 시제품과 같은 말)

## 압축 파일

- zip·7z·rar·tar.gz 등을 두 번 누르거나 `⌘↓`로 열면 폴더처럼 들어간다. 목록·정렬·경로 막대·`⌘↑`가 폴더와 같다.
  읽기는 맥에 들어 있는 libarchive(`/usr/lib/libarchive.2.dylib`)로 한다 (따로 설치할 것 없음). 읽지 못하는 압축 파일은 기본 앱으로 연다
- 안은 읽기만 한다: 새 폴더·이름 바꾸기·휴지통·붙여넣기를 누르면 "압축 파일 안은 읽기만 해요"라고 알린다
- 안의 파일 열기와 `⌘C` 복사는 임시 폴더(`$TMPDIR/Sakadu/archive-…`)에 꺼낸 뒤에 한다 (꺼내는 동안 "압축 파일에서 꺼내는 중…").
  복사한 것을 다른 폴더에 `⌘V`로 붙여넣으면 꺼내기가 된다. 압축 파일 안의 압축 파일은 꺼내서 기본 앱으로 연다
- `Space` 훑어보기는 막고 알린다 (디스크에 없는 파일이라 훑어보기 판이 보일 수 없다)
- 읽기·꺼내기는 뒷줄에서 한다. 규칙과 알림 문구는 공용 코드(`src/archive_mac.rs`, `src/archive_path.rs`)에 있다

## 다음 단계

- 파일 작업 더하기: 복제 `⌘D`, 끌어 놓기, 우클릭 메뉴, 오래 걸리는 복사의 진행 표시와 그만두기
- 예전 맥 시제품의 알림·되돌리기 처리(`src/mac/app.rs`)를 공용 창구로 바꾸기
- 찾기 더하기: 지금 폴더로 좁히기, 읽지 못한 폴더(권한) 알리기, 설정 창의 찾을 곳
- 작업 공간 저장(지금 화면 따라가기), 세션 복원, 즐겨찾기 편집
- 명령 메뉴 `⌘K`(초성 검색), 옆 칸 미리 보기 카드, 설정 창, 우클릭 메뉴, 끌어 놓기
- Intel 맥까지 한 파일로(유니버설) 묶기, CI에서 빌드·`--selftest`
