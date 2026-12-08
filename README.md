**한국어** | [English](README.en.md)

# Sakadu

폴더 여러 개를 한 창에 띄워 놓고, 디스크 어디에 있는 파일이든 이름만 치면 바로 찾는 Windows 파일 관리자.

![작업 공간 레일과 두 칸 화면, 썸네일, 고른 사진의 미리 보기 카드](docs/screenshot-main.png)

**[최신 버전 받기](https://github.com/noddish/sakadu/releases/latest)** · Windows 11 · 설치 없이 exe 하나 · 무료 오픈소스

## 기능

- **바로 찾기**: Ctrl+F를 누르고 몇 글자만 치면 디스크 전체에서 바로 나와요(180만 개에서 10~20ms). 결과는 왼쪽 패널에 남아서 하나씩 열어 볼 수 있어요. 공유폴더·USB도 넣어 두면 함께 찾아요.
- **한 창에 여러 폴더**: 화면을 2·3·4칸으로 나누고 칸마다 탭을 열어요. 보기 방식(자세히·목록·아이콘)도 칸마다 골라요. 탭은 끌어서 다른 칸으로 옮기고, 칸 사이 가운데를 끌면 가로·세로가 함께 바뀌어요. 칸이 좁아도 자세히 보기는 유형 열부터 줄이고, 그래도 모자라면 옆으로 밀어 모든 열을 봐요(설정에서 열 숨기기로 바꿀 수 있어요). 지금 칸은 공간 색의 옅은 테두리로 알려 줘요.
- **Ctrl+K 명령 메뉴**: 열린 탭·고정한 곳·최근 위치로 가고, 명령을 이름이나 초성으로 찾아 실행해요.
- **폴더 안에서 찾기**: 칸 머리의 돋보기를 누르면 이 폴더에서 바로 걸러 봐요. 도구 막대의 단추로 새 폴더를 만들고, 경로 줄에 마우스를 올리면 나오는 단추로 폴더 경로를 복사해요.
- **탐색기와 같은 동작**: 우클릭 메뉴, 복사 진행 창, 끌어서 놓기가 탐색기와 같아요. 우클릭 메뉴는 자주 쓰는 줄만 위에 두고 나머지는 **더 보기**에 모아요. 잘못 옮기면 알림의 **되돌리기**나 Ctrl+Z.
- **열지 않고 확인**: 파일을 고르고 Space를 누르면 따로 뜨는 큰 창(훑어보기)으로 보여요. ↑↓로 다른 파일로 넘기고, Space나 Esc로 닫아요. 그림·글뿐 아니라 PDF(모든 쪽을 휠로), 동영상·소리(바로 재생), 한글(hwp) 문서, SVG, 포토샵(psd)·일러스트레이터(ai)도 보여요. gif는 움직이고, html은 PC의 Edge로 그린 화면으로 보여요(인터넷에서 받은 html은 코드로). 워드·파워포인트·엑셀 문서는 Office가 없어도 모든 쪽을 휠로 넘겨 봐요(함께 든 `sakadu-office.exe`가 그려요). 엑셀은 보이는 시트를 화면 그대로 쪽으로 나눠 보여 주고, 그림·차트가 든 문서나 10MB가 넘는 문서는 Windows 미리 보기 처리기가 설치돼 있으면 처리기로 보여요. 참고할 파일은 미리 보기 창(Alt+P)에 고정해 둬요. 고를 때마다 옆 칸 아래에 작은 카드로 보고 싶으면 설정 → 일반에서 **자동 미리 보기 카드**를 켜요.
- **압축 파일도 폴더처럼**: zip·7z·tar 파일을 두 번 누르면 폴더처럼 들어가 안을 둘러봐요. 안의 파일은 바로 열거나 끌어서 꺼내고, 안은 읽기만 해요.
- **작업 공간**: 레일에서 작업 공간을 바꿔요. 레일은 설정에서 왼쪽·오른쪽·위·아래로 옮길 수 있어요. 공간마다 화면(칸·탭)과 고정한 곳, 색, 아이콘(목록에서 고르거나, 직접 만든 정사각형 PNG 그림도 돼요)을 따로 기억해요. 공간 아이콘과 고정한 곳, '모든 공간'의 즐겨찾기는 끌어서 순서를 바꾸고(즐겨찾기는 그룹에 넣고 서로 옮겨요), 끄는 동안 다른 것이 비켜서 놓일 자리를 보여 줘요. 새 탭에는 고정한 곳과 최근 위치가 바로 보여요.
- **사이드바**: 고정한 곳이나 즐겨찾기 폴더를 누르면 새 탭에서 열리고(Ctrl+클릭은 지금 탭), 이미 다른 칸에 열린 폴더면 그 탭으로 가요. 둘 다 설정에서 끌 수 있어요. '모든 공간'에는 바탕 화면·다운로드 같은 사용자 폴더와 드라이브를 설정에서 골라 내 PC 아래에 늘 띄워 두고, 드라이브는 쓴 용량을 막대로 봐요.
- **NAS**: 로그인이 필요한 공유는 Windows 로그인 창으로 열고, 연결이 끊기면 마지막으로 본 목록을 보여 줘요.
- **가벼움**: 런타임·웹뷰 없이 Rust와 Direct2D로 직접 그려요. 다크 모드는 Windows 설정을 따라가요.

![도구 막대에서 늘어난 검색 입력 칸과 결과 패널, 글 파일의 미리 보기 카드](docs/screenshot-search.png)

![어두운 테마의 네 칸 화면과 새 탭 시작 화면](docs/screenshot-dark.png)

## 시작하기

1. [Releases](https://github.com/noddish/sakadu/releases/latest)에서 `Sakadu-버전-windows-x64.zip`을 받아 풀어요. 함께 든 `sakadu-office.exe`는 `sakadu.exe` 옆에 그대로 두세요(훑어보기에서 워드·파워포인트·엑셀을 그려요).
2. `sakadu.exe`를 실행해요. "Windows의 PC 보호" 창이 뜨면 **추가 정보 → 실행**(아직 코드 서명이 없어요).
3. 디스크 전체 검색은 검색(Ctrl+F)을 열면 보이는 **검색 서비스 설치**를 한 번 누르면 켜져요(관리자 승인 한 번).

설정(왼쪽 아래 톱니)에서 기본 파일 관리자로 쓰기, 트레이에서 대기(창을 닫아도 단축키로 검색), 테마·단축키를 바꿔요. 사용법은 F1.

## 자주 쓰는 키

| 키 | 하는 일 |
|---|---|
| Ctrl+F | 디스크 전체 검색 |
| Ctrl+K | 명령 메뉴 |
| 글자 입력 | 지금 폴더에서 바로 걸러 보기 (Esc로 해제) |
| Ctrl+1 ~ Ctrl+5 | 화면 나누기 |
| Tab / Shift+Tab | 다음 칸 / 이전 칸 |
| Ctrl+T / Ctrl+W | 새 탭 / 탭 닫기 |
| Space | 훑어보기 (고른 파일을 큰 창으로, 다시 누르거나 Esc로 닫기) |
| Alt+P | 미리 보기 창 |
| Ctrl+B / Ctrl+D | 사이드바 목록으로 이동 / 이 공간에 고정 |
| Ctrl+Z | 방금 한 파일 작업 되돌리기 |

나머지 단축키는 설정 → **단축키**에서 보고 바꿔요.

## 알아 두면 좋은 것

<details>
<summary>검색 서비스와 개인 정보</summary>

- NTFS 디스크의 파일 목록에서 **파일·폴더 이름만** 읽어 메모리에 둬요(180만 개에 120MB쯤). 파일 내용은 읽지 않고, 인덱스를 디스크에 저장하지도 않아요.
- 네트워크 코드가 없어서 밖으로 나가는 것이 없어요. 앱과 서비스(SakaduIndex)는 이 PC 안의 파이프로만 주고받아요.
- 검색한 Windows 계정이 탐색기로 열어 볼 수 있는 것만 결과에 나와요. 확인 절차: [docs/search-permissions-check.md](docs/search-permissions-check.md)
- 검색어: 띄어 쓰면 모두 포함, 끝에 `\`를 붙이면 경로로, `|`로 나누면 그중 하나(`견적 2026 | 계약서`).
- 서비스는 `C:\Program Files\Sakadu`에 복사해 등록해요. 앱을 새 버전으로 바꿔도 서비스는 다시 설치할 때만 갱신돼요.

</details>

<details>
<summary>기본 파일 관리자, 트레이 대기</summary>

- 설정 → 일반에서 켜요. 현재 사용자 설정(HKCU)만 바꾸고, 끄면 원래대로 되돌려요.
- 실행 파일은 `%LOCALAPPDATA%\Programs\Sakadu`에 복사해 등록해요. 새로 받은 `sakadu.exe`를 실행하면 떠 있던 창을 이어받고 이 사본도 바꿔요.
- 트레이에 숨은 Sakadu를 완전히 끝내려면 트레이 아이콘을 오른쪽 클릭하고 **끝내기**.

</details>

<details>
<summary>지우는 방법</summary>

1. 설정에서 **기본 파일 관리자로 사용**·**트레이에서 대기**를 끄고, 검색 서비스를 **제거**해요.
2. 압축을 푼 폴더와 `%APPDATA%\Sakadu`(설정·즐겨찾기), `%LOCALAPPDATA%\Programs\Sakadu`(있으면)를 지워요.

</details>

## 문제가 생기면

[Issues](https://github.com/noddish/sakadu/issues)에 남겨 주세요. `sakadu.exe --log`로 실행한 뒤 `%TEMP%\sakadu.log`를 함께 올려 주시면 큰 도움이 돼요(폴더 경로가 들어 있으니 확인 후 올려 주세요).

## 직접 빌드하기

stable Rust(MSVC, edition 2024)와 Windows SDK가 있으면 돼요.

```
cargo build --release
cargo test
```

<details>
<summary>개발 메모</summary>

- 경로가 길어 링커가 LNK1104로 실패하면 빌드 출력만 짧은 경로로: `$env:CARGO_TARGET_DIR = "$env:TEMP\sakadu-target"`
- 셸·서비스와 붙는 테스트와 성능 측정: `cargo test --release -- --ignored --nocapture`
- 시험용 환경 변수: `SAKADU_THEME=dark|light`, `SAKADU_TRAY=0|1`, `SAKADU_ISOLATED=1`(쓰고 있는 Sakadu와 따로 뜨는 시험 창. `APPDATA`·`LOCALAPPDATA`도 다른 폴더로 돌려 두세요)
- 릴리스: `Cargo.toml`의 `version`을 올리고 `v0.7.0` 같은 태그를 푸시하면 GitHub Actions가 초안 릴리스를 만들어요.
- 코드: `app.rs`(레이아웃·입력·그리기)와 `app/`(패널·검색·미리 보기·명령 메뉴·시작 화면·설정), `index.rs`·`service.rs`(검색 인덱스·서비스), `shell.rs`(셸 메뉴·파일 작업), `archive.rs`(압축 파일 안 읽기), `thumbs.rs`·`page.rs`(미리 보기 그림·html 화면 찍기), `listing.rs`(폴더 읽기)
- Office 도우미: `office/`는 본체와 따로 된 작업 공간이에요(`cd office; cargo build --release`). 만든 `sakadu-office.exe`를 `sakadu.exe` 옆에 두면 훑어보기가 워드·파워포인트·엑셀 문서를 [Craft](https://github.com/storytold/wordcraft)(wordcraft·deckcraft·gridcraft, MIT OR Apache-2.0)로 직접 그려요(`src/office.rs`가 표준 입출력으로 주고받아요). 없으면 Windows 미리 보기 처리기로 보여요. 릴리스 묶음의 라이선스 고지 `sakadu-office-notices.txt`는 `office/notices.ps1`이 만들어요.
- 공통 코드: `src/lib.rs`에 묶인 모듈(칸·탭 상태, 저장 형식, 이름 검색과 검색어 규칙, 자연 정렬)은 Windows API 없이도 빌드돼요. macOS 버전을 준비하려고 CI가 macOS에서 `cargo test --lib`로 확인해요.
- 맥 시제품: `src/mac/` (`cargo build --features mac-app --bin sakadu-mac`). 맥 검색은 자체 색인(`src/mac/search.rs`)이에요: 켜면 홈 폴더와 응용 프로그램 폴더의 이름을 훑어 메모리에만 두고, 맥의 변경 기록(FSEvents)으로 최신으로 둬요.

기여는 환영해요. 큰 변경은 이슈로 먼저 이야기해 주세요.

</details>

## 이름과 라이선스

사카두(Sakadu)는 눈이 한 곳에서 다른 곳으로 휙 옮겨 가는 움직임, 사카드(saccade)에서 따왔어요. [GPL-3.0-or-later](LICENSE).
