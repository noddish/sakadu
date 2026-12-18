# 사카두 v0.25.1 중복 코드와 성능 점검

[Windows 정식 릴리스 v0.25.1](https://github.com/noddish/sakadu/releases/tag/v0.25.1) · 2026-12-17 공개 · [기준 코드 2733ba2](https://github.com/noddish/sakadu/tree/2733ba29c7fc79e9a20366d3e596827746459f21)

> 이 보고서의 수정 후 수치와 줄 번호는 [v0.25.1 기준 정리본](https://github.com/noddish/sakadu/tree/36dbac5af7da077a873a9284c9ab7be0fa972d05)을 가리킨다. 이후 [#195](https://github.com/noddish/sakadu/pull/195)의 Mac 사이드바가 합쳐져 폴더 트리 최적화도 [공용 코드](../src/side_tree.rs)로 옮겼다. [#211](https://github.com/noddish/sakadu/pull/211)의 새 Mac 시작 화면과 바로 거르기 동작도 함께 반영했다.

릴리스 당시 저장소에 있던 Windows 앱, Office 도구, 공용 코드, 새 Mac 앱과 이전 Mac 시제품을 함께 조사했다. 번호가 붙은 릴리스는 Windows용이다.

| 확인 항목 | 수정 전 | 수정 후 |
|---|---:|---:|
| 6줄 이상 같은 구간 | 43쌍 | **21쌍** |
| 이 중 가장 긴 구간 | 21줄 | 10줄 |
| 파일 1만 개의 선택을 복원하며 목록을 갱신하는 시간 | 4.31ms | **2.65ms** |
| 한글 이름 1만 개 정렬에 쓴 CPU 시간 | 48.29ms | **27.44ms** |

시간은 Linux에서 만든 시험 자료의 중앙값이다. 목록 갱신 시간은 약 39% 줄었다. 폴더를 디스크에서 읽거나 화면을 그리는 시간은 포함하지 않았다. Windows는 탐색기 정렬을 계속 쓰므로 아래의 한글 정렬 수치는 Windows에 적용하지 않는다.

## 이번에 묶은 부분

| 기능 | 바꾼 내용 | 유지한 동작 |
|---|---|---|
| 검색 | [색인](../src/index.rs)과 외부 검색의 이름 점수 계산을 통합했다. 상위 후보가 가득 차면 최저점보다 낮은 결과는 개수만 센다. [검색어](../src/query.rs) 분리와 한글 처리를 공유한다. | 접근 권한을 먼저 검사하고, 동점 순서와 경로 조건을 유지한다. |
| 정렬과 목록 | [자연 정렬](../src/natural.rs)의 임시 배열, 빈 필터에서 이름 변환, [파일 목록](../src/pane.rs) 전체가 보일 때의 추가 배열을 줄였다. 하위 폴더와 파일 목록에서 정렬 기준을 공유한다. | 숨은 항목의 선택 해제, 트리의 하위 경로, 원래 파일 이름을 유지한다. |
| 설정과 작업 공간 | [세션](../src/session.rs)의 읽기·쓰기와 [작업 공간](../src/workspaces.rs) 안에 든 세션의 처리를 공유한다. 고정 항목과 즐겨찾기의 이름 처리도 합쳤다. | 저장 형식을 유지한다. Windows에서 빈 탭의 기본 위치는 시작 시와 작업 공간 전환 시에 각각 기존 규칙을 쓴다. |
| 원본 보호 | [설정 사본](../src/util.rs)을 남기는 경로를 통합했다. 글자 해석이나 형식 검사에 실패해도 백업에 실패하면 다음 저장 전에 다시 시도한다. 복사가 끝나야 사본 이름을 붙인다. | 저장을 막아 원본을 보존한다. 같은 초에 생긴 손상 파일의 내용이 다르면 번호를 붙인다. 최초 이전 사본은 계속 한 번만 만든다. |
| 메뉴와 글자 | [메뉴](../src/ui/menu.rs)의 배치·누른 위치·단축키·스크롤에서 같은 순회 규칙을 쓴다. [말줄임](../src/typo.rs)과 날짜 너비 측정에서 임시 문자열 생성을 줄였다. | 여러 열, 구분선, 한글과 이모지 경계를 유지한다. |
| 공용 화면 | [카드와 스크롤 막대](../src/ui.rs), [시작 화면](../src/ui/start.rs)의 클릭·스크롤, [오른쪽 미리 보기](../src/ui/preview_pane.rs)의 배치를 공유한다. | 카드마다 다른 테두리와 고대비 설정을 유지한다. 오른쪽 미리 보기는 Windows와 예전 Mac 시제품에만 쓰인다. |
| Windows 화면 | [종류·아이콘과 칸 복원](../src/app.rs), [키 이동](../src/app/messages.rs), 고정·즐겨찾기 이름 변경, 일반·대량 선택 메뉴, 검색 결과와 사이드바의 반복 작업을 줄였다. | 격자 마지막 줄, 그룹, 숨김, 이름 바꾸기, 저장 실패 시 복원 규칙을 유지한다. |
| Windows 파일 작업 | [파일 열기·번호 조회·자원 해제](../src/win.rs), [되돌리기](../src/undo.rs) 결과 분류, 숨긴 파일 조회와 셸 메뉴 처리를 공유한다. | 필요한 권한은 작업별로 지정한다. 없어진 항목은 복구 성공 수도 재시도 목록도 늘리지 않는다. |
| 문서와 그림 | PDF와 Office 보조 프로그램 실행 및 쪽 크기 검사를 공유한다. [Office 도구](../office/src/main.rs)는 렌더링할 쪽의 크기만 조회한다. PSD·PNG 숫자 읽기와 손상 문서 시험 코드를 [한곳](../src/bytes.rs)에 모았다. | 쪽 범위·크기 오류를 걸러낸다. 보조 프로그램과 본체가 주고받는 형식은 유지한다. |
| Mac 파일 작업 | [압축 목록 순회](../src/archive_mac.rs), [되돌릴 기록과 오류 처리](../src/jobs.rs), [결과 안내](../src/fileops.rs), [Swift 연결부](../mac-app/bridge/src/lib.rs)의 경로·설정 처리를 공유한다. | 되돌릴 경로와 파일 번호를 다시 확인한다. 작업 묶음을 복사하지 않고 실패한 경로를 한 번만 모은다. |
| Mac 화면 | [목록](../mac-app/Sources/Sakadu/FileList.swift)·아이콘의 키 처리, [명령 메뉴와 검색](../mac-app/Sources/Sakadu/Controls.swift), 탭을 닫은 뒤의 처리, 복제·휴지통 이동 전 선택 확인, 사이드바 이름 입력 칸을 묶었다. | 입력 초점, 접근성 이름, 다시 열기 순서, 확인 및 취소 동작을 각각 유지하도록 구성했다. 실제 앱 실행 확인은 남아 있다. |

## 중복 구간 43쌍 전체

아래 줄 번호를 누르면 수정 전 소스를 볼 수 있다. **정리**는 같은 기준으로 다시 검사했을 때 해당 쌍이 사라진 경우다. **축소**는 계산을 합친 뒤에도 호출부 일부가 남은 경우다. 남은 21쌍 중 9쌍은 시험, 10쌍은 플랫폼별 화면·연결부, 2쌍은 시안·자동 검사다.

표에서 Rust 경로의 `src/`와 Swift 경로의 `mac-app/Sources/Sakadu/`는 생략했다. 마지막 열의 두 숫자는 수정 후 두 구간의 시작 줄이다.

| 번호 | 길이 | 첫 구간 | 둘째 구간 | 처리와 근거 | 현재 줄 |
|---:|---:|---|---|---|---|
| 1 | 21 | [FileList.swift · 96](https://github.com/noddish/sakadu/blob/v0.25.1/mac-app/Sources/Sakadu/FileList.swift#L96) | [IconGrid.swift · 148](https://github.com/noddish/sakadu/blob/v0.25.1/mac-app/Sources/Sakadu/IconGrid.swift#L148) | **정리** 목록·아이콘 보기의 같은 키와 콜백을 공유한다. | — |
| 2 | 13 | [app/start.rs · 187](https://github.com/noddish/sakadu/blob/v0.25.1/src/app/start.rs#L187) | [mac/app/start.rs · 178](https://github.com/noddish/sakadu/blob/v0.25.1/src/mac/app/start.rs#L178) | **축소** 시작 화면의 스크롤 계산과 클릭 판정은 공유한다. 창별 탭 갱신과 한계 보정이 6줄 남았다. | 183 / 174 |
| 3 | 11 | [PathBar.swift · 363](https://github.com/noddish/sakadu/blob/v0.25.1/mac-app/Sources/Sakadu/PathBar.swift#L363) | [Search.swift · 636](https://github.com/noddish/sakadu/blob/v0.25.1/mac-app/Sources/Sakadu/Search.swift#L636) | **정리** 경로 필터와 검색 입력 칸이 초점 처리를 공유한다. | — |
| 4 | 10 | [app/layout.rs · 252](https://github.com/noddish/sakadu/blob/v0.25.1/src/app/layout.rs#L252) | [mac/app.rs · 4783](https://github.com/noddish/sakadu/blob/v0.25.1/src/mac/app.rs#L4783) | **후보** 분할선 교차점과 가로·세로 판정 순서는 같다. 공용 판정값을 각 창의 Hit로 바꿀 수 있다. | 252 / 4769 |
| 5 | 10 | [mac-app/bridge/src/lib.rs · 797](https://github.com/noddish/sakadu/blob/v0.25.1/mac-app/bridge/src/lib.rs#L797) | [ui/toolbar.rs · 25](https://github.com/noddish/sakadu/blob/v0.25.1/src/ui/toolbar.rs#L25) | **분리** 도구 막대 필드는 C와 Rust 사이의 전달 규약이다. 필드 순서와 형식의 일치를 별도 시험으로 확인하는 편이 안전하다. | 817 / 25 |
| 6 | 9 | [shell.rs · 2393](https://github.com/noddish/sakadu/blob/v0.25.1/src/shell.rs#L2393) | [shell.rs · 2502](https://github.com/noddish/sakadu/blob/v0.25.1/src/shell.rs#L2502) | **정리** 끌어놓기 시험의 원본·대상 폴더와 셸 객체 준비를 공유한다. | — |
| 7 | 9 | [mac/view.rs · 883](https://github.com/noddish/sakadu/blob/v0.25.1/src/mac/view.rs#L883) | [mac/view.rs · 918](https://github.com/noddish/sakadu/blob/v0.25.1/src/mac/view.rs#L918) | **후보** 옛 Mac 시제품의 명령·검색 편집 칸 배치다. 공통 위치 계산만 추출 가능하다. | 883 / 918 |
| 8 | 9 | [app/preview.rs · 357](https://github.com/noddish/sakadu/blob/v0.25.1/src/app/preview.rs#L357) | [mac/app/preview_pane.rs · 187](https://github.com/noddish/sakadu/blob/v0.25.1/src/mac/app/preview_pane.rs#L187) | **정리** 오른쪽 미리 보기의 단추·제목·본문 위치를 공유한다. | — |
| 9 | 9 | [app/messages.rs · 1164](https://github.com/noddish/sakadu/blob/v0.25.1/src/app/messages.rs#L1164) | [app/messages.rs · 1204](https://github.com/noddish/sakadu/blob/v0.25.1/src/app/messages.rs#L1204) | **정리** 묶음·격자 보기의 좌우 이동을 공통 함수에서 계산한다. | — |
| 10 | 9 | [app/layout.rs · 334](https://github.com/noddish/sakadu/blob/v0.25.1/src/app/layout.rs#L334) | [mac/app.rs · 4876](https://github.com/noddish/sakadu/blob/v0.25.1/src/mac/app.rs#L4876) | **후보** 열 경계·정렬 키 판정은 열 배치 구조에 넣을 수 있다. 창별 클릭 결과는 따로 둔다. | 334 / 4862 |
| 11 | 9 | [App.swift · 2896](https://github.com/noddish/sakadu/blob/v0.25.1/mac-app/Sources/Sakadu/App.swift#L2896) | [App.swift · 3039](https://github.com/noddish/sakadu/blob/v0.25.1/mac-app/Sources/Sakadu/App.swift#L3039) | **시험** Mac 창 시험에서 현재 목록 이름을 얻는 도우미를 공유할 수 있다. | 2896 / 3039 |
| 12 | 8 | [shell.rs · 2453](https://github.com/noddish/sakadu/blob/v0.25.1/src/shell.rs#L2453) | [shell.rs · 2522](https://github.com/noddish/sakadu/blob/v0.25.1/src/shell.rs#L2522) | **정리** 셸의 비동기 복사 완료를 기다리는 반복문을 공유한다. | — |
| 13 | 8 | [shell.rs · 2406](https://github.com/noddish/sakadu/blob/v0.25.1/src/shell.rs#L2406) | [shell.rs · 2522](https://github.com/noddish/sakadu/blob/v0.25.1/src/shell.rs#L2522) | **정리** 같은 대기 함수로 합치고 첫 시험의 추가 대기를 유지한다. | — |
| 14 | 8 | [shell.rs · 2406](https://github.com/noddish/sakadu/blob/v0.25.1/src/shell.rs#L2406) | [shell.rs · 2453](https://github.com/noddish/sakadu/blob/v0.25.1/src/shell.rs#L2453) | **정리** 복사와 이동 시험의 메시지 처리를 같은 함수로 합쳤다. | — |
| 15 | 8 | [mac/view/smoke.rs · 726](https://github.com/noddish/sakadu/blob/v0.25.1/src/mac/view/smoke.rs#L726) | [mac/view/smoke.rs · 753](https://github.com/noddish/sakadu/blob/v0.25.1/src/mac/view/smoke.rs#L753) | **시험** 옛 Mac 시제품의 클릭 시험은 이벤트 생성만 공유할 수 있다. 버튼과 위치는 시험별로 다르다. | 726 / 753 |
| 16 | 8 | [mac/view.rs · 739](https://github.com/noddish/sakadu/blob/v0.25.1/src/mac/view.rs#L739) | [mac/view.rs · 769](https://github.com/noddish/sakadu/blob/v0.25.1/src/mac/view.rs#L769) | **후보** 옛 Mac 시제품의 검색·명령 키 변환만 공유할 수 있다. 미처리 키 전달은 다르다. | 739 / 769 |
| 17 | 8 | [jobs/desk.rs · 717](https://github.com/noddish/sakadu/blob/v0.25.1/src/jobs/desk.rs#L717) | [jobs/desk.rs · 742](https://github.com/noddish/sakadu/blob/v0.25.1/src/jobs/desk.rs#L742) | **시험** 되돌리기·다시 실행 시험에서 파일 준비를 공통화할 수 있다. 이름 충돌 조건은 구분한다. | 709 / 734 |
| 18 | 8 | [gfx.rs · 22](https://github.com/noddish/sakadu/blob/v0.25.1/src/gfx.rs#L22) | [mac/gfx.rs · 161](https://github.com/noddish/sakadu/blob/v0.25.1/src/mac/gfx.rs#L161) | **분리** 그리기 인터페이스는 같지만 실제 두 운영체제의 그래픽 호출과 자원은 다르다. | 22 / 161 |
| 19 | 8 | [app/messages.rs · 1166](https://github.com/noddish/sakadu/blob/v0.25.1/src/app/messages.rs#L1166) | [app/messages.rs · 1187](https://github.com/noddish/sakadu/blob/v0.25.1/src/app/messages.rs#L1187) | **정리** 페이지 이동과 처음·끝 이동을 공통 함수로 모았다. | — |
| 20 | 8 | [CommandMenu.swift · 302](https://github.com/noddish/sakadu/blob/v0.25.1/mac-app/Sources/Sakadu/CommandMenu.swift#L302) | [Search.swift · 748](https://github.com/noddish/sakadu/blob/v0.25.1/mac-app/Sources/Sakadu/Search.swift#L748) | **정리** 명령·검색 결과 표의 설정과 연결 순서를 공유한다. | — |
| 21 | 8 | [App.swift · 2140](https://github.com/noddish/sakadu/blob/v0.25.1/mac-app/Sources/Sakadu/App.swift#L2140) | [App.swift · 2464](https://github.com/noddish/sakadu/blob/v0.25.1/mac-app/Sources/Sakadu/App.swift#L2464) | **시험** Mac 실제 창 시험의 활성 칸·대기 준비를 공유할 수 있다. | 2140 / 2464 |
| 22 | 7 | [mac/app.rs · 8572](https://github.com/noddish/sakadu/blob/v0.25.1/src/mac/app.rs#L8572) | [mac/app.rs · 8615](https://github.com/noddish/sakadu/blob/v0.25.1/src/mac/app.rs#L8615) | **시험** 다른 디스크로 옮기는 시험 두 곳에서 임시 위치 준비만 공유할 수 있다. | 8558 / 8601 |
| 23 | 7 | [mac/app.rs · 8140](https://github.com/noddish/sakadu/blob/v0.25.1/src/mac/app.rs#L8140) | [mac/app.rs · 8691](https://github.com/noddish/sakadu/blob/v0.25.1/src/mac/app.rs#L8691) | **시험** 옛 시제품 목록 메뉴 시험의 초기 상태를 도우미로 뺄 수 있다. | 8126 / 8677 |
| 24 | 7 | [app/start.rs · 91](https://github.com/noddish/sakadu/blob/v0.25.1/src/app/start.rs#L91) | [mac/app/start.rs · 94](https://github.com/noddish/sakadu/blob/v0.25.1/src/mac/app/start.rs#L94) | **정리** 시작 화면의 보이는 범위와 항목 위치 판정을 공유한다. | — |
| 25 | 7 | [app/messages.rs · 1187](https://github.com/noddish/sakadu/blob/v0.25.1/src/app/messages.rs#L1187) | [app/messages.rs · 1206](https://github.com/noddish/sakadu/blob/v0.25.1/src/app/messages.rs#L1206) | **정리** 다른 보기의 페이지 이동도 같은 규칙을 쓴다. | — |
| 26 | 7 | [Sidebar.swift · 465](https://github.com/noddish/sakadu/blob/v0.25.1/mac-app/Sources/Sakadu/Sidebar.swift#L465) | [Sidebar.swift · 834](https://github.com/noddish/sakadu/blob/v0.25.1/mac-app/Sources/Sakadu/Sidebar.swift#L834) | **정리** 사이드바 항목·작업 공간 입력 칸의 속성을 공유한다. 글꼴과 이름표는 따로 준다. | — |
| 27 | 7 | [App.swift · 2144](https://github.com/noddish/sakadu/blob/v0.25.1/mac-app/Sources/Sakadu/App.swift#L2144) | [App.swift · 3162](https://github.com/noddish/sakadu/blob/v0.25.1/mac-app/Sources/Sakadu/App.swift#L3162) | **시험** Mac 창 시험의 대기 도우미를 한곳에 두고 종료 조건을 인수로 받을 수 있다. | 2144 / 3162 |
| 28 | 6 | [shell.rs · 2437](https://github.com/noddish/sakadu/blob/v0.25.1/src/shell.rs#L2437) | [shell.rs · 2502](https://github.com/noddish/sakadu/blob/v0.25.1/src/shell.rs#L2502) | **정리** 셸 복사·이동 시험의 준비를 한곳에 모았다. | — |
| 29 | 6 | [shell.rs · 2393](https://github.com/noddish/sakadu/blob/v0.25.1/src/shell.rs#L2393) | [shell.rs · 2437](https://github.com/noddish/sakadu/blob/v0.25.1/src/shell.rs#L2437) | **정리** 세 번째 시험도 같은 준비 함수를 사용한다. | — |
| 30 | 6 | [mac/view.rs · 151](https://github.com/noddish/sakadu/blob/v0.25.1/src/mac/view.rs#L151) | [mac/view/settings.rs · 194](https://github.com/noddish/sakadu/blob/v0.25.1/src/mac/view/settings.rs#L194) | **분리** AppKit 뷰마다 필요한 시스템 메서드 선언이다. 별도 상속 구조를 만들 실익이 작다. | 151 / 194 |
| 31 | 6 | [mac/app.rs · 10304](https://github.com/noddish/sakadu/blob/v0.25.1/src/mac/app.rs#L10304) | [mac/app.rs · 10366](https://github.com/noddish/sakadu/blob/v0.25.1/src/mac/app.rs#L10366) | **시험** 옛 시제품의 미리 보기 고정 복원 시험에서 초기 상태를 공유할 수 있다. | 10290 / 10352 |
| 32 | 6 | [mac/app.rs · 8539](https://github.com/noddish/sakadu/blob/v0.25.1/src/mac/app.rs#L8539) | [mac/app.rs · 9076](https://github.com/noddish/sakadu/blob/v0.25.1/src/mac/app.rs#L9076) | **시험** 옛 시제품의 디스크·작업 시험에서 초기 상태를 공유할 수 있다. | 8525 / 9062 |
| 33 | 6 | [jobs.rs · 197](https://github.com/noddish/sakadu/blob/v0.25.1/src/jobs.rs#L197) | [mac/app.rs · 2666](https://github.com/noddish/sakadu/blob/v0.25.1/src/mac/app.rs#L2666) | **정리** 작업 묶음의 실패 사유와 되돌리기 결과 문구를 공유한다. 실행 순서는 앱별로 둔다. | — |
| 34 | 6 | [cfb.rs · 534](https://github.com/noddish/sakadu/blob/v0.25.1/src/cfb.rs#L534) | [psd.rs · 881](https://github.com/noddish/sakadu/blob/v0.25.1/src/psd.rs#L881) | **정리** 문서 손상 시험의 바이트 변경 절차를 공유한다. | — |
| 35 | 6 | [cfb.rs · 526](https://github.com/noddish/sakadu/blob/v0.25.1/src/cfb.rs#L526) | [psd.rs · 867](https://github.com/noddish/sakadu/blob/v0.25.1/src/psd.rs#L867) | **정리** 같은 시험의 난수 시작값과 생성기를 공유한다. | — |
| 36 | 6 | [app/modal.rs · 407](https://github.com/noddish/sakadu/blob/v0.25.1/src/app/modal.rs#L407) | [app/modal.rs · 512](https://github.com/noddish/sakadu/blob/v0.25.1/src/app/modal.rs#L512) | **정리** 일반·대량 메뉴의 표시 문구와 명령 번호를 공유한다. | — |
| 37 | 6 | [app/fav_ui.rs · 585](https://github.com/noddish/sakadu/blob/v0.25.1/src/app/fav_ui.rs#L585) | [mac/app.rs · 4231](https://github.com/noddish/sakadu/blob/v0.25.1/src/mac/app.rs#L4231) | **후보** 즐겨찾기를 고정으로 옮길 때 추가·저장 실패 복구가 같다. 앱별 알림과 저장 순서를 분리한 뒤 묶을 수 있다. | 579 / 4217 |
| 38 | 6 | [app/fav_ui.rs · 498](https://github.com/noddish/sakadu/blob/v0.25.1/src/app/fav_ui.rs#L498) | [app/fav_ui.rs · 685](https://github.com/noddish/sakadu/blob/v0.25.1/src/app/fav_ui.rs#L685) | **정리** 고정 항목과 즐겨찾기의 이름 편집 준비를 공유한다. | — |
| 39 | 6 | [app/commands.rs · 93](https://github.com/noddish/sakadu/blob/v0.25.1/src/app/commands.rs#L93) | [mac/app/commands.rs · 83](https://github.com/noddish/sakadu/blob/v0.25.1/src/mac/app/commands.rs#L83) | **분리** 공용 명령 메뉴의 클릭 결과를 각 앱의 Hit로 바꾸는 코드다. 변환 계층을 유지한다. | 94 / 83 |
| 40 | 6 | [PathBar.swift · 378](https://github.com/noddish/sakadu/blob/v0.25.1/mac-app/Sources/Sakadu/PathBar.swift#L378) | [Search.swift · 650](https://github.com/noddish/sakadu/blob/v0.25.1/mac-app/Sources/Sakadu/Search.swift#L650) | **정리** 입력 칸 초기화와 포커스 전달을 같은 클래스에서 처리한다. | — |
| 41 | 6 | [CommandMenu.swift · 313](https://github.com/noddish/sakadu/blob/v0.25.1/mac-app/Sources/Sakadu/CommandMenu.swift#L313) | [Search.swift · 772](https://github.com/noddish/sakadu/blob/v0.25.1/mac-app/Sources/Sakadu/Search.swift#L772) | **정리** 검색과 명령 표를 감싸는 스크롤 뷰의 설정을 공유한다. | — |
| 42 | 6 | [design/mac-prototype/app.js · 359](https://github.com/noddish/sakadu/blob/v0.25.1/design/mac-prototype/app.js#L359) | [design/mac-prototype/app.js · 1749](https://github.com/noddish/sakadu/blob/v0.25.1/design/mac-prototype/app.js#L1749) | **후보** Mac 디자인 시안의 화면 갱신 순서가 겹친다. 앱 배포 코드와 독립적으로 정리할 수 있다. | 359 / 1749 |
| 43 | 6 | [.github/workflows/ci.yml · 50](https://github.com/noddish/sakadu/blob/v0.25.1/.github/workflows/ci.yml#L50) | [.github/workflows/ci.yml · 67](https://github.com/noddish/sakadu/blob/v0.25.1/.github/workflows/ci.yml#L67) | **분리** 두 운영체제의 자동 검사 준비 단계가 같다. 실제 설치와 시험은 달라 별도 작업을 유지한다. | 50 / 67 |

## 모양이 조금씩 다른 코드와 후속 순서

이전 Windows 보고서의 40개 항목을 릴리스 소스와 대조했을 때 19개는 이미 반영됐고, 15개는 남은 부분이 있었으며, 6개는 따로 두는 편이 나았다. 아래 번호는 **이전 보고서의 항목 번호**다. 위의 43쌍은 별도 기준으로 셌다.

| 이전 번호 | 이번 변경과 남은 범위 |
|---|---|
| 2·6·13·15·30 | 하위 폴더 결과 전달, 파일 종류 조회, 큰 바이트부터 읽는 정수, 저장된 칸 복원, 키보드 이동을 합쳤다. 목록과 아이콘을 따로 보내는 작업은 전달 시점이 다르다. |
| 4·37 | 일반 파일과 보조 프로그램 자원을 자동으로 닫고, PDF·Office 실행을 묶었다. 폴더 열거, 시작 잠금과 검색 서비스의 권한 설정은 해제 순서와 실패 처리가 다르다. |
| 5·9·12·31 | 카드 7곳, 스크롤 손잡이 3곳, 고정·즐겨찾기 이름 편집과 분할선 이동을 정리했다. 고정 미리 보기와 설정의 그림자, 작업 공간 이름을 배치하는 순서, 마우스 잡기와 놓기는 화면별로 유지했다. |
| 16·19·25·29 | 그림 디코더 초기화, 안쪽 테두리, 나타나는 효과, 미리 보기 300ms 대기 기준은 추가 후보다. 실패 이유, 그림이 실제 그려졌는지, 애니메이션 중첩 여부를 함께 시험해야 한다. |

| 우선순위 | 확인할 위치 | 다음에 묶을 수 있는 단위와 제약 |
|---|---|---|
| 높음 | [미리 보기](../src/app/preview.rs) · [카드](../src/app/preview_card.rs) · [미디어](../src/app/media.rs) · [작은 그림](../src/thumbs.rs) | 대기 시간과 남은 시간 계산을 공유하고 타이머를 거는 시점은 각 화면에서 정한다. 그림 읽기는 실패 이유가 필요한 경우와 빈 그림으로 넘어가는 경우를 구분한다. |
| 높음 | [검색 색인](../src/index.rs) · [Mac 이름 트리](../src/nametree.rs) · [Windows 검색](../src/app/palette.rs) · [Mac 검색](../src/search.rs) | 경로 조립의 부모 순회와 검색 범위 필터를 비교한다. 폴더별 검색 결과 기억, 대소문자, 점으로 시작하는 파일, 사용자별 권한이 다르다. 대량 이름 갱신은 수정 중 유지해야 할 이전 이름의 복사량부터 잰다. |
| 중간 | [Windows 셸](../src/shell.rs) · [폴더](../src/folders.rs) · [서비스](../src/service.rs) | 한 폴더에서 메뉴를 만들다 일반 방식으로 넘어갈 때 부모 폴더를 다시 찾는다. 결과 재사용을 검토한다. 프로세스 잠금과 통신 권한은 수명과 소유자가 달라 나눠 둔다. |
| 중간 | [Mac 경로 막대](../mac-app/Sources/Sakadu/PathBar.swift) · [탭](../mac-app/Sources/Sakadu/FolderTabStrip.swift) · [목록](../mac-app/Sources/Sakadu/FileList.swift) | 끌어놓을 경로와 허용 동작 판정을 공유할 수 있다. 탭 전환, 행 강조, 폴더로 들어가는 시간은 별도다. |
| 중간 | [작업 공간](../src/app/workspace_ui.rs) · [즐겨찾기](../src/app/fav_ui.rs) · [설정](../src/app/settings_ui.rs) | 긴 이름을 입력한 뒤 선택 범위와 초점을 맞추는 순서를 실제 창에서 먼저 비교한다. 화면 효과는 각 그리기 단계의 시작과 끝을 함께 묶을 수 있다. |
| 낮음 | [Office 본체](../src/office.rs) · [별도 도구](../office/src/main.rs) | 지원 확장자와 최대 크기는 양쪽이 지켜야 하는 규약이다. 독립 빌드를 유지하면서 같은 예제 파일로 양쪽을 확인할 수 있다. |
| 낮음 | [옛 Mac 시제품](../src/mac/app.rs) · [새 Mac 작업 처리](../src/jobs/desk.rs) | 작업 결과 문구는 공유했다. 창에서 비동기로 작업을 이어 가는 순서와 다시 실행 기록은 서로 달라 유지했다. 시제품의 화면 전체를 새 Swift 앱에 연결하지 않는다. |

## 검사 범위와 재현

[검사 스크립트](../scripts/check-duplicates.py)는 저장소가 추적하는 Rust, Swift, C와 헤더, Python, 셸, PowerShell, YAML, JavaScript, HTML, CSS 파일을 읽는다. 자동 시험·시안·자동 검사 설정을 포함하며 잠금 파일, 이미지, 설명 문서, 빌드 결과물은 제외한다. 릴리스는 170개 파일 108,558줄, 수정본은 공용 미리 보기와 검사 도구를 더해 172개 파일 108,960줄이다.

- 앞뒤 공백을 지우고, 주석으로 시작하는 줄과 글자·숫자·밑줄이 없는 줄을 건너뛴다. 남은 줄이 연속 6줄 이상 같으면 한 쌍으로 센다.
- 같은 파일 안에서는 겹치지 않는 구간만 센다. 더 긴 일치 안에 든 짧은 일치는 다시 세지 않는다. 같은 구간이 세 군데 있으면 세 쌍이 된다.
- 이 방식은 변수명이나 조건 순서가 다르면 놓칠 수 있다. 기능별 검토와 이전 보고서 대조를 병행했다. **43쌍은 이 검사 조건에서 확인한 전체 목록**이다.

```sh
python3 scripts/check-duplicates.py v0.25.1
python3 scripts/check-duplicates.py 36dbac5
cargo test --locked --release --lib -- --include-ignored --test-threads=1
cargo test --locked --manifest-path office/Cargo.toml
cargo check --locked --target x86_64-pc-windows-msvc --all-targets
cargo check --locked --manifest-path office/Cargo.toml --target x86_64-pc-windows-msvc --all-targets
cargo check --locked --target aarch64-apple-darwin --lib --features mac-app --bin sakadu-mac -p sakadu -p sakadu-bridge
cargo check --locked --target aarch64-apple-darwin -p sakadu-bridge --tests
```

### 확인한 결과

- Linux 공용 코드 399건에 별도 성능 시험 5건을 포함해 **404건**, Office **15건**이 통과했다. 원본은 이 환경에서 `/dev/null`이 별도 마운트여서 일반 파일 시험 한 건이 실패했다. Linux용 시험만 `/proc/version`으로 바꿨다. 제품의 마운트 판정은 유지했다.
- Windows 본체·Office와 Mac용 Rust 코드·연결부가 각 운영체제 대상 컴파일 검사를 통과했다. Swift 22개 파일의 구문을 이전 버전과 대조했다. 구문 분석기가 기존 `Pane.swift`에서 내던 표시 한 건 외에 새로 생긴 오류는 없었다.
- 별도 비교 시험에서 이름 37,249쌍의 정렬 순서와 약 30만 항목의 검색 개수·점수·순서가 같았다. 메뉴와 글자 배치 등 25,928가지, 키 이동 1,863,680가지, 검색 결과 목록 501개도 기존 계산과 일치했다.
- 목록 시간은 두 버전의 `cargo test --release --lib bench_reload_all_selected -- --ignored --nocapture --test-threads=1`을 번갈아 12번씩 실행한 결과다. 실행당 세 번, 버전당 총 36회 측정했다. 매번 1만 개 항목이 모두 선택됐는지 검사했다.
- 정렬은 `보고서 {n * 7919 % 10000}.txt` 형태의 UTF-16 이름 1만 개를 `natural::cmp_z`로 정렬한 7회 중앙값이다. 검색 속도는 검색어와 경로 조건에 따라 달라지므로 일괄 개선율을 제시하지 않는다.
- 1,000개 항목의 4열 메뉴에서 높이, 누른 줄, 단축키, 선택 줄 스크롤 계산의 임시 메모리 할당이 각각 1·2·9·3회에서 0회가 됐다. Linux 디버그 빌드에서 해당 계산만 따로 측정했다.

### 실제 기기에서 남은 확인

- **Windows** — 한글 검색과 권한이 다른 폴더, 여러 열의 키 이동, 긴 이름 편집, 복사·이동·되돌리기, 고대비와 PDF·Office 여러 쪽 미리 보기를 확인한다.
- **Mac** — [빌드 안내](../mac-app/README.md)에 따라 Swift 앱을 빌드하고 `--selftest`를 실행한다. 목록·아이콘 단축키, 검색과 명령 메뉴의 초점·너비, 탭 재열기, 사이드바 이름 편집, 디스크 간 이동을 확인한다.
- 현재 환경은 Linux라 실제 운영체제 창 조작, Swift 컴파일, 운영체제별 파일 작업 실행은 확인하지 못했다. 이 저장소의 자동 검사는 `main`에 반영하거나 PR(검토 요청)을 열 때 실행된다.

## 이전 Windows 보고서 40개 항목 재확인

[기존 조사](duplication-report.md)의 기준은 v0.19.0이다. 아래 표는 **이번 수정 전 v0.25.1**(`2733ba2`)의 소스와 변경 이력을 대조한 결과다. 경로는 `src/` 기준이다. 번호 하나에 여러 제안이 있으면 추가로 묶을 만한 부분이 있을 때 ‘잔여’로 표시했다. ‘분리’는 차이를 유지하는 편이 좋은 경우다.

| 번호 | 항목 | 판정 | v0.25.1에서 확인한 근거 |
|---:|---|---|---|
| 1 | 설정 파일 | 반영 | `util.rs`의 `load_config`, `save_config`, `config_lines`, `known_config`를 세션·작업 공간·즐겨찾기·단축키·맨 위 고정·검색 폴더에 적용했다. 사본 실패 예외는 아래에 적었다. |
| 2 | 작업 결과 전달 | 잔여 | `shell.rs`의 `post_box`, `spawn_post`로 대부분 통합했다. `app.rs::spawn_child_listing`은 결과 하나를 직접 보낸다. `spawn_listing`은 목록과 아이콘을 따로 보내므로 유지한다. |
| 3 | 타이머 | 반영 | `app.rs`의 `set_timer`, `kill_timer`로 통합했다. `popup.rs`는 별개 창의 수명을 따른다. |
| 4 | Windows 자원 해제 | 잔여 | `win.rs::OwnedHandle`이 토큰·파이프·작업 개체·프로세스·볼륨을 처리한다. `undo.rs`, `hide.rs`, `folders.rs`, `office.rs` 등은 직접 닫는다. `main.rs::StartupLock`은 잠금 해제 순서를 지켜야 한다. |
| 5 | 카드 그리기 | 잔여 | `app/preview.rs::paint_preview`와 `app/settings_ui.rs`의 `Item::Card`는 테두리 색만 다르다. 메뉴·드래그 카드에는 별도 그림자·여백 규칙이 있다. |
| 6 | 확장자·파일 종류 | 잔여 | `util.rs::ext_lower`에 점 파일 규칙을 반영했다. 종류 저장·조회는 `app.rs::type_info`, `app/sidebar.rs::type_of`, `app/palette.rs`, `app/preview.rs`의 `types.entry`에 남았다. 아이콘만 필요한 경우 이름 복사를 피할 수 있다. |
| 7 | 좌표 변환 | 반영 | `app.rs`의 `screen_dip`, `cursor_dip`, `cursor_dip_over_me`로 묶었다. |
| 8 | 입력 상자 | 반영 | `app.rs`의 `set_edit_text`, `set_edit_sel`, `set_cue`, `replace_sel`, `edit_sel`을 공유한다. |
| 9 | 스크롤 | 잔여 | `ui.rs`의 `hbar`, `Grid::bar`, `scroll_metrics`에 손잡이 길이와 위치 계산이 반복된다. `ui/commands.rs`, `ui/menu.rs`, `app/scroll.rs`, `app/sidebar.rs`, `app/settings_ui.rs`의 항목 노출 규칙은 고정 줄과 여백이 다르다. |
| 10 | 그림 픽셀 변환 | 반영 | `shell.rs::bitmap_icon`이 `thumbs.rs::read_bitmap_within`을 256픽셀 제한으로 호출한다. |
| 11 | 시험 폴더 | 반영 | `defaultfm.rs`, `folders.rs`, `page.rs`, `thumbs.rs`에 `testutil.rs::fresh_dir`을 적용했다. `ws_icon.rs`의 `Temp`는 자동 정리까지 맡는다. |
| 12 | 이름 편집 시작 | 잔여 | `app/fav_ui.rs`의 `begin_pin_rename`과 `begin_fav_rename`에 패널 고정, 입력과 선택, 배치, 초점 처리가 반복된다. `app/workspace_ui.rs::begin_workspace_rename`은 배치가 먼저다. |
| 13 | 숫자·문자 읽기 | 잔여 | `bytes.rs`로 리틀 엔디언 정수와 UTF-16LE 해석을 묶었다. `psd.rs::be32`와 `ws_icon.rs::png_size`의 큰 바이트부터 읽는 식이 같다. |
| 14 | 날짜 변환 | 반영 | `listing.rs`와 `group.rs`가 `civil_from_days`, `days_from_civil`, `DAYS_TO_1970`을 공유한다. |
| 15 | 칸 복원 | 잔여 | `app.rs::App::new`와 `app/workspace_ui.rs::apply_screen`이 활성 탭, 정렬, 열 너비, 보기, 분할 범위를 각각 계산한다. 빈 탭의 기본 위치는 각각 `Computer`, `Start`다. 저장된 칸이 없을 때 기존 보기 유지 여부도 다르다. |
| 16 | 그림 읽기 | 잔여 | `thumbs.rs`에 `wic`과 `decode_bytes`가 있다. `app/preview.rs`, `app/media.rs`는 같은 초기화를 반복한다. `gfx.rs`는 실패 원인을 돌려줘야 한다. |
| 17 | Windows 문자열 해제 | 반영 | `shell.rs`의 `take_pwstr`, `display_name`, `known_folder`를 여러 모듈에서 공유한다. |
| 18 | 설정 선택지 | 반영 | `app/settings_ui.rs`의 `opt_index`, `opt_labels`, `opt_at`, `widget_size`를 쓰고 방향키 이동 한도도 각 표 길이에서 구한다. |
| 19 | 선택·초점 테두리 | 잔여 | `ui/paint.rs`의 `item_bg`, `ui.rs`의 `focus_ring`, `accent_ring`, `edit_frame`으로 주요 중복을 묶었다. 1픽셀 안쪽 선은 같은 `inset(0.5, 0.5)` 계산이 남았다. |
| 20 | 글꼴·비트맵 | 반영 | `gfx.rs`의 `bgra_bitmap`, `system_fonts`, `find_family`, `user_locale`, `set_ellipsis`, `glyph_size`, `touch`, `image_alpha`로 묶었다. |
| 21 | 설정 키와 이름 | 분리 | `GroupKey::label`, `palette.rs::ink_on`은 공유한다. `ui/rail.rs`, `ui/ws_switch.rs`의 문자열 키와 `group.rs`, `pane.rs`의 숫자 식별자는 짧은 한 줄 검색이며 저장 규칙이 다르다. |
| 22 | 그리기 연결 | 분리 | `gfx.rs`의 `impl sakadu::ui::Canvas for Gfx`는 전달 메서드가 많으나 `fit_name`, `glyph_sized`는 전용 처리다. 전달부 변경은 Windows 호출부 전반에 영향을 준다. |
| 23 | 창 등록·모서리 | 분리 | `win.rs`의 `register_class`, `dwm_set`, `round_corners`, `create_host`를 공유한다. `main.rs`의 본창은 커서 로드 오류를 반환하고 다른 창은 기본값으로 계속한다. |
| 24 | 탭 다시 그리기 | 분리 | `app/scroll.rs::clamp_all`은 공유한다. `app/tabs.rs::toggle_hidden`은 전체, `set_sort`는 한 칸, `app/file_ops.rs::refresh_tops`는 바뀐 탭만 갱신한다. |
| 25 | 나타나는 효과 | 잔여 | `app/commands.rs`, `app/view_menu.rs`, `app/paint.rs`, `app/sidebar.rs`에 `push_fade` 성공 후 `pop_fade` 짝이 반복된다. 이동 방향·시간·중첩 그리기는 보존해야 한다. |
| 26 | 하위 경로 판정 | 반영 | `query.rs`, `droptarget.rs`, `folders.rs`, `archive_path.rs`, `pane.rs`가 `util.rs::rest_under`를 쓰고 자기 자신 포함 여부는 호출부에서 정한다. |
| 27 | 오류 문구 | 반영 | `errtext.rs`의 `win`, `io`를 공유하고 `fileops.rs::own_reason`은 파일 작업 전용 문구를 유지한다. |
| 28 | 즐겨찾기 이동·복구 | 반영 | `app/fav_ui.rs`의 `save_favs_or_restore`, `side_rows_moved`, `favorites.rs`의 `move_item_to`로 묶었다. |
| 29 | 미리 보기 재시작·대기 | 잔여 | `app/preview.rs`에 `Preview::restart`와 `loading_due`가 있다. `app/preview_card.rs`도 300밀리초 기준을 직접 쓴다. 카드는 그림이 실제로 표시됐는지 확인한 뒤에만 타이머를 건다. |
| 30 | 키보드 이동 | 잔여 | `app/messages.rs::move_cursor_key`의 묶음·가로·격자 보기에서 페이지·처음·끝 키와 이동 후 처리가 세 번 반복된다. |
| 31 | 마우스 입력 | 잔여 | `win.rs`의 `point_of`, `track_leave`와 `main.rs::top_edge_hit`은 공유한다. `app/messages.rs::on_mouse_move`의 분할 비율, `app/fav_ui.rs` 등에서 마우스를 잡고 놓는 호출이 남았다. |
| 32 | 확인창·모니터 크기 | 분리 | `app.rs::ask_yes`, `win.rs::work_area`를 공유한다. `app/modal.rs`, `main.rs`의 별도 경고창은 버튼, 기본 선택, 창 제목이 다르다. |
| 33 | 검색 서비스 | 반영 | `service.rs`의 `ok_head`, `parse_hit`, `parse_limit`, `run_elevated`로 통합했다. |
| 34 | 시간·검색어 | 반영 | `listing.rs::format_time`은 `local_time`, `index.rs`의 두 검색어 해석기는 `Query::parse_with`를 공유한다. |
| 35 | 한글·말줄임 | 반영 | `hangul.rs`의 `fold`, `initial_index`, 시험용 `decompose`와 `typo.rs::last_fitting`으로 묶었다. |
| 36 | 기존 함수 재사용 | 반영 | `palette.rs::mix`, `util.rs`의 이름 검사·`same_file`·`local_dir`·`wide`, `natural.rs::cmp_str`를 공유한다. `listing.rs`의 끝 문자 없는 입력은 빈 값 규칙을 유지한다. |
| 37 | Windows 소규모 반복 | 잔여 | `win.rs`의 `DRIVE_FIXED`, `fs_name`과 `shell.rs::drop_effect_format`은 공유한다. `thumbs.rs`와 `office.rs`의 하위 프로세스 옵션, `main.rs`와 `service.rs`의 보안 속성 변환, `shell.rs`와 `archive.rs`의 항목 열거는 반복된다. |
| 38 | 시험용 그림판 | 반영 | `ui/test_canvas.rs::Rec`을 `ui/rail.rs`와 `ui/paint.rs`가 함께 쓴다. |
| 39 | 탭·탐색 | 반영 | `Pane::remove_tab`, `app/nav.rs::open_loc`, `util.rs::wrap_step`, `app/workspace_ui.rs::run_space_cmd`를 공유한다. `app/sidebar.rs::show_side_menu`는 메뉴가 열리기 전 잡은 경로를 써야 한다. |
| 40 | 상수·색 목록 | 분리 | `draw.rs`의 `Color::WHITE`, `R::cx`, `R::cy`와 `ui.rs::divider`는 공유한다. `workspaces.rs::COLORS`는 `palette.rs::ACCENTS`와 순서가 다르고 시스템 색도 제외한다. |

### 이전 보고서에서 별도로 언급한 네 가지

| 항목 | v0.25.1에서 확인한 상태 |
|---|---|
| 검색 서비스 메모리 회수 | `3611e46`에서 `service.rs`의 `PipeSecurity::drop`이 `LocalFree`를 호출하도록 고쳤다. |
| 검색 폴더 설정 경로 | `8461cd0` 이후 `folders.rs`도 `util.rs::config_file`을 통해 설정 폴더를 찾는다. |
| 단축키·검색 폴더 원본 | `keys.rs`와 `folders.rs`는 모르는 머리글일 때 `load_config`가 사본을 시도한다. 단, 형식·문자 해석 실패 시 `keep_aside` 자체의 실패는 무시한다. 읽기 실패와 같은 재시도 처리를 고려할 수 있다. |
| 긴 고정·즐겨찾기 이름 | `app/fav_ui.rs`는 글자 입력 후 배치하고 `app/workspace_ui.rs`는 먼저 배치한다. 순서 차이는 확인했다. 긴 이름이 밀려 보이는지는 Windows에서 재현이 필요하다. |
