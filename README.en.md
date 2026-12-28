[한국어](README.md) | **English**

# Sakadu

A Windows file manager that keeps several folders open side by side and finds any file on your disk as you type its name.

![The workspace rail, two panes, thumbnails and the preview card for the selected photo](docs/screenshot-main.png)

**[Download the latest release](https://github.com/noddish/sakadu/releases/latest)** · Windows 11 · a single exe, no installer · free and open source

> The interface is Korean only for now.

## Features

- **Instant search**: press Ctrl+F, type a few letters, and results from the whole disk show up right away (10–20 ms over 1.8 million entries). Results stay in the left panel so you can open them one by one. Add a shared folder or USB drive and it's searched too.
- **New tabs show you around**: the **이런 것도 돼요** ("you can also do this") cards at the top of a new tab suggest features you haven't used yet. Click one and it does it right away, then tells you the shortcut. Features you have used drop out, and you can turn the cards off with **써 볼 기능 보이기** in Settings → General.
- **Several folders in one window**: split into 2, 3 or 4 panes, each with its own tabs and its own view (details, list or icons). Drag a tab to move it to another pane, or drag the point where the dividers meet to resize both ways at once. In a narrow pane the details view first narrows the type column, then scrolls sideways so every column stays visible (Settings can switch this to hiding columns). The active pane gets a faint border in the workspace color.
- **Ctrl+K command menu**: jump to an open tab, pinned place or recent location, or find and run a command by name (Korean initial consonants work too).
- **Find in this folder**: the magnifier in the pane header filters the current folder right away. A toolbar button makes a new folder, and a button that appears when you hover the path row copies the folder path.
- **Works like Explorer**: right-click menus, the copy progress dialog and drag and drop behave as they do in Explorer. The right-click menu keeps the common rows on top and gathers the rest under **더 보기** (more). Moved something by mistake? While a menu is open, press the letter shown after a row's name (as in 복사(C)) to pick that row. Moved something by mistake? Use the **되돌리기** (undo) button on the notice, or Ctrl+Z.
- **Sorting and pin to top**: right-click an empty spot and use **정렬 기준** (sort by) to choose name, date modified, type, size or date created, ascending or descending. **유형** (type) sorts by file extension: all .jpg files sit together, then all .pdf files, and files without an extension (such as README) always come last. Clicking the type column header in the details view does the same. Right-click a file or folder and choose **맨 위에 고정** (pin to top, Ctrl+P) to keep it at the top of the list under any sort. Like frozen rows in a spreadsheet, pinned rows stay in view while you scroll. Pins belong to the folder, so they are the same in every workspace.
- **Group by**: right-click an empty spot and use **분류 방법** (group by) to group the list by name, date modified, type, size or date created. Dates fall into groups such as today, yesterday, this week and last week, types into one group per extension (‘JPG 파일’, ‘PDF 파일’), and each group gets a header with its name and item count. Each pane remembers its own choice.
- **Look before you open**: select a file and press Space to see it in a separate large window (quick look). ↑↓ move to other files; Space or Esc closes it. Besides pictures and text it shows PDFs (every page, scroll with the wheel), video and audio (plays right away), Hangul (hwp) documents, SVG, Photoshop (psd) and Illustrator (ai) files. GIFs move, and HTML files show the rendered page, drawn by the Edge on your PC (HTML downloaded from the internet shows its code). Word, PowerPoint and Excel files show every page even without Office (the bundled `sakadu-office.exe` draws them). Excel shows the visible sheets as on screen, split into pages; files with pictures or charts, or over 10 MB, go to the Windows preview handler if one is installed. Pin a reference file in the preview pane (Alt+P). Each time you select a file, a small card also shows it at the bottom of the other pane (**자동 미리 보기 카드**, auto preview card). It is on in a new install; turn it off in Settings → General.
- **Archives open like folders**: double-click a zip, 7z or tar file to browse inside it. Open files straight from it or drag them out; the inside is read-only.
- **Compress and extract**: right-click files or folders and choose **압축하기** (compress) to make a zip in the same folder, or right-click an archive and choose **압축 풀기** (extract) to unpack it there (zip, 7z, rar and the tar family). Progress shows as a percentage, Esc stops it and Ctrl+Z undoes it. Korean names stay intact. Password-protected archives and alz/egg files can't be extracted.
- **Workspaces**: switch workspaces from the list at the top of the sidebar. In Settings → 화면 (Display), **작업 공간 표시** turns it into a row of icons (the rail), which you can place on the left, right, top or bottom, or a carousel. Each one remembers its own layout (panes and tabs), pinned places, color and icon (pick one from the list, or use a square PNG of your own). Drag workspace icons, pinned places and the favorites shown in every workspace to reorder them (favorites can also go into groups or move between the two); the others slide aside to show where it will land. A new tab opens on your pinned places and recent locations.
- **Sidebar**: clicking a pinned place or favorite folder opens it in a new tab (Ctrl+click uses the current tab), and a folder already open in another pane takes you to that tab; both can be turned off in Settings. The sidebar has two parts, the places pinned to this workspace and the part shown in every workspace (This PC and favorites); Settings lets you choose which comes first. In the part shown in every workspace you can choose user folders such as Desktop and Downloads, and drives, to keep listed below '내 PC' (This PC); drives show how full they are with a bar.
- **NAS**: shares that need a sign-in open through the Windows sign-in dialog, and a dropped connection shows the last list you saw.
- **Light**: no runtime or web view; it's Rust drawing with Direct2D. Choose dark mode under 테마 (theme) in Settings → 화면 (Display); 시스템 (system) follows your Windows setting.

![The search field grown out of the toolbar, the results panel and the preview card for a text file](docs/screenshot-search.png)

![Dark theme with four panes and the new tab start page](docs/screenshot-dark.png)

## Getting started

1. Grab `Sakadu-<version>-windows-x64.zip` from [Releases](https://github.com/noddish/sakadu/releases/latest) and unzip it. Keep the bundled `sakadu-office.exe` next to `sakadu.exe` (it draws Word, PowerPoint and Excel files in quick look).
2. Run `sakadu.exe`. If Windows shows "Windows protected your PC", click **More info → Run anyway** (the exe isn't code-signed yet).
3. For whole-disk search, open search (Ctrl+F), press **검색 서비스 설치** (install search service) once and approve the admin prompt.

In Settings (the Sakadu icon at the top left) you can use Sakadu as the default file manager, keep it in the tray so the search hotkey works after closing the window, and change the theme and shortcuts. Press F1 for usage tips.

## Keys you'll use most

| Key | What it does |
|---|---|
| Ctrl+F | Search the whole disk |
| Ctrl+K | Command menu |
| Just start typing | Filter the current folder (Esc clears) |
| Ctrl+1 – Ctrl+5 | Change the pane layout |
| Tab / Shift+Tab | Next / previous pane |
| Ctrl+T / Ctrl+W | New tab / close tab |
| Space | Quick look (the selected file in a large window; press again or Esc to close) |
| Alt+P | Preview pane |
| Ctrl+B / Ctrl+D | Go to the sidebar list / pin to this workspace |
| Ctrl+P | Pin the selected files or folders to the top of the list / unpin |
| Ctrl+Z | Undo the last file operation |

All other shortcuts are listed (and can be changed) in Settings → **단축키** (Shortcuts).

## Good to know

<details>
<summary>Search service and privacy</summary>

- It reads **only file and folder names** from the NTFS file table and keeps them in memory (about 120 MB for 1.8 million entries). File contents are never read and the index isn't saved to disk.
- File names, searches and settings never leave your PC. The app and the service (SakaduIndex) talk only over a local pipe. The internet is used only to check for and download a new version (see **Updates** below).
- Results only include what the searching Windows account can open in Explorer. How this was checked: [docs/search-permissions-check.md](docs/search-permissions-check.md)
- Query syntax: spaces mean all words, a trailing `\` searches paths, `|` means any of them (`견적 2026 | 계약서`).
- The service is copied to `C:\Program Files\Sakadu`. Updating the app doesn't update the service until you reinstall it.

</details>

<details>
<summary>Updates</summary>

- When a new version is out, **새 버전 · 업데이트** (new version, update) appears at the top of the window. Click it and Sakadu downloads the new version, replaces itself and starts again with the same tabs. × hides it for a day.
- It asks GitHub whether there is a new version when it starts, when you come back to its window, and every 10 minutes while it is open. It sends only the app name and version. Turn off **새 버전 알리기** (tell me about new versions) in Settings → 정보 (About; 일반 (General) on the Mac) and it stops asking. Even then, **지금 확인** (check now) next to it asks once, and you can update from there.
- A download that doesn't match the SHA-256 published with the release is not installed.
- On the Mac you may be asked for folder access again after an update.

</details>

<details>
<summary>Default file manager and tray</summary>

- Turn them on in Settings → 일반 (General). Only current-user settings (HKCU) change, and turning them off restores the previous values.
- The exe is copied to `%LOCALAPPDATA%\Programs\Sakadu`. Running a newly downloaded `sakadu.exe` takes over from the running window and updates that copy.
- To quit completely from the tray, right-click the tray icon and choose **끝내기** (quit).

</details>

<details>
<summary>Uninstalling</summary>

1. In Settings, turn off **기본 파일 관리자로 사용** and **트레이에서 대기**, and **remove** the search service.
2. Delete the unzipped folder, `%APPDATA%\Sakadu` (settings and favorites) and `%LOCALAPPDATA%\Programs\Sakadu` (if present).

</details>

## Found a problem?

Please open an [issue](https://github.com/noddish/sakadu/issues). Running `sakadu.exe --log` and attaching `%TEMP%\sakadu.log` helps a lot (it contains folder paths, so check it before posting).

## Building

You need stable Rust (MSVC, edition 2024) and the Windows SDK.

```
cargo build --release
cargo test
```

<details>
<summary>Development notes</summary>

- If the linker fails with LNK1104 because the path is too long, move only the build output: `$env:CARGO_TARGET_DIR = "$env:TEMP\sakadu-target"`
- Tests that touch the shell or the service, and benchmarks: `cargo test --release -- --ignored --nocapture`
- Test switches: `SAKADU_THEME=dark|light`, `SAKADU_TRAY=0|1`, `SAKADU_ISOLATED=1` (a test window that runs next to your own Sakadu; also point `APPDATA` and `LOCALAPPDATA` elsewhere)
- Releases: bump `version` in `Cargo.toml` and push a tag like `v0.7.0`; GitHub Actions builds a draft release.
- Code: `app.rs` (layout, input, drawing) and `app/` (panels, search, preview, command menu, start page, settings), `index.rs`·`service.rs` (search index and service), `shell.rs` (shell menus, file operations), `archive.rs` (reading inside archives), `pack.rs` (compress and extract, shared with the Mac app), `thumbs.rs`·`page.rs` (preview pictures, HTML page shots), `listing.rs` (folder reading)
- Shared code: the modules in `src/lib.rs` (pane and tab state, saved formats, name search and query rules, natural sort) build without the Windows API. To prepare a macOS version, CI checks them on macOS with `cargo test --lib`.
- Mac prototype: `src/mac/` (`cargo build --features mac-app --bin sakadu-mac`). Mac search uses its own index (shared code `src/search.rs`, also used by the new Mac app in `mac-app/`): once turned on, it reads the names under the home folder and the app folders into memory only, and keeps them current with the macOS change log (FSEvents).

Contributions are welcome. Please open an issue first for big changes.

</details>

## Name and license

Sakadu comes from *saccade*, the quick jump your eyes make from one point to another. [GPL-3.0-or-later](LICENSE).
