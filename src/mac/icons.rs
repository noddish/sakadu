//! 파일 아이콘과 Finder '종류' 이름. 둘 다 맥이 디스크의 그 파일을 보고 정하므로, 그릴 때마다 물으면
//! 꺼진 네트워크 폴더나 잠든 디스크에서 창이 멈춘다. 창에서는(go_live 뒤) 그리는 쪽이 읽어 둔 것만 받고,
//! 아직 없는 것은 뒷줄이 읽어 메인 줄로 돌려준 뒤 다시 그린다. 그동안은 종류(폴더, 확장자)의 아이콘이 보인다.
//! 창이 아닌 곳(시험, 그림 만들기)에서는 지금처럼 그 자리에서 읽는다 (읽어 두지도 않는다: 결과가 그대로다)

use dispatch2::DispatchQueue;
use objc2::rc::Retained;
use objc2_app_kit::{NSImage, NSWorkspace};
use objc2_foundation::NSString;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, mpsc};

/// 읽어 둔 것(아이콘과 종류 이름)이 이만큼 차면 다 비우고 다시 모은다 (보이는 것은 곧 다시 읽는다)
const KEEP_MAX: usize = 4000;
/// 읽는 뒷줄의 수. 하나가 응답 없는 디스크에 붙잡혀도 다른 하나가 나머지를 읽는다
const WORKERS: usize = 2;

/// 뒷줄에 묻는 것
#[derive(Clone, PartialEq, Eq, Hash)]
enum Ask {
    Icon(String),
    Kind(String),
}

/// 뒷줄의 답
enum Answer {
    Icon(String, Image),
    Kind(String, String),
}

/// 뒷줄에서 만든 아이콘을 메인 줄로 넘기는 상자
struct Image(Retained<NSImage>);

// SAFETY: 뒷줄은 이 그림을 만든 뒤 더 쓰지 않고 메인 줄에 한 번 넘긴다 (NSImage는 한 번에 한 줄에서만 쓰면 된다)
unsafe impl Send for Image {}

/// 창에서 쓰는 것: 뒷줄에 묻는 길과, 답이 온 뒤 다시 그려 달라고 부를 것
struct Live {
    tx: mpsc::Sender<Ask>,
    redraw: fn(),
}

#[derive(Default)]
struct Store {
    /// 경로의 아이콘
    icons: HashMap<String, Retained<NSImage>>,
    /// 경로의 종류 이름 (읽지 못했으면 빈 글)
    kinds: HashMap<String, String>,
    /// 종류(확장자나 UTI)의 아이콘. 디스크를 보지 않는다
    types: HashMap<String, Retained<NSImage>>,
    /// 뒷줄에 물어 두고 답을 기다리는 것
    asked: HashSet<Ask>,
    live: Option<Live>,
}

impl Store {
    fn ask(&mut self, ask: Ask) {
        if let Some(live) = &self.live
            && self.asked.insert(ask.clone())
        {
            let _ = live.tx.send(ask);
        }
    }

    fn make_room(&mut self) {
        if self.icons.len() + self.kinds.len() + self.types.len() >= KEEP_MAX {
            self.icons.clear();
            self.kinds.clear();
            self.types.clear();
        }
    }
}

thread_local! {
    static STORE: RefCell<Store> = RefCell::default();
}

/// 창을 띄울 때 메인 줄에서 한 번 부른다: 이제부터 아이콘과 종류 이름은 뒷줄이 읽고, 답이 오면 redraw를 부른다
pub fn go_live(redraw: fn()) {
    let (tx, rx) = mpsc::channel::<Ask>();
    let rx = Arc::new(Mutex::new(rx));
    for _ in 0..WORKERS {
        let rx = rx.clone();
        std::thread::spawn(move || {
            loop {
                // 기다리는 동안만 잠근다 (읽는 동안에는 다른 뒷줄이 다음 것을 받는다)
                let ask = {
                    let Ok(rx) = rx.lock() else { return };
                    rx.recv()
                };
                let Ok(ask) = ask else { return };
                // 이 줄은 앱이 끝날 때까지 돈다: 읽을 때마다 풀을 비운다
                let answer = objc2::rc::autoreleasepool(|_| match ask {
                    Ask::Icon(path) => {
                        let img = Image(read_icon(&path));
                        Answer::Icon(path, img)
                    }
                    Ask::Kind(path) => {
                        let kind = crate::gfx::Gfx::type_description(&path).unwrap_or_default();
                        Answer::Kind(path, kind)
                    }
                });
                DispatchQueue::main().exec_async(move || got(answer));
            }
        });
    }
    STORE.with(|s| s.borrow_mut().live = Some(Live { tx, redraw }));
}

/// 뒷줄의 답을 적어 두고 다시 그려 달라고 한다 (메인 줄에서)
fn got(answer: Answer) {
    let redraw = STORE.with(|s| {
        let mut s = s.borrow_mut();
        s.make_room();
        match answer {
            Answer::Icon(path, img) => {
                s.asked.remove(&Ask::Icon(path.clone()));
                s.icons.insert(path, img.0);
            }
            Answer::Kind(path, kind) => {
                s.asked.remove(&Ask::Kind(path.clone()));
                s.kinds.insert(path, kind);
            }
        }
        s.live.as_ref().map(|l| l.redraw)
    });
    if let Some(redraw) = redraw {
        redraw();
    }
}

fn read_icon(path: &str) -> Retained<NSImage> {
    NSWorkspace::sharedWorkspace().iconForFile(&NSString::from_str(path))
}

/// 그 경로의 Finder 아이콘. 창에서는 아직 읽지 않았으면 None을 주고 뒷줄에 묻는다 (답이 오면 다시 그린다)
pub fn icon(path: &str) -> Option<Retained<NSImage>> {
    STORE.with(|s| {
        let mut s = s.borrow_mut();
        if s.live.is_none() {
            return Some(read_icon(path));
        }
        let known = s.icons.get(path).cloned();
        if known.is_none() {
            s.ask(Ask::Icon(path.to_string()));
        }
        known
    })
}

/// 그 경로의 Finder '종류' 이름 (읽지 못하면 빈 글). 창에서는 아직 읽지 않았으면 None을 주고 뒷줄에 묻는다
pub fn kind(path: &str) -> Option<String> {
    STORE.with(|s| {
        let mut s = s.borrow_mut();
        if s.live.is_none() {
            return Some(crate::gfx::Gfx::type_description(path).unwrap_or_default());
        }
        let known = s.kinds.get(path).cloned();
        if known.is_none() {
            s.ask(Ask::Kind(path.to_string()));
        }
        known
    })
}

/// 창 시험: 그 경로의 아이콘을 뒷줄이 읽어 두었는지
pub fn has_icon(path: &str) -> bool {
    STORE.with(|s| s.borrow().icons.contains_key(path))
}

/// 종류(확장자나 "public.folder" 같은 UTI)의 아이콘. 디스크의 파일을 보지 않는다. 창에서는 한 번 물은 것을 적어 둔다
pub fn type_icon(ty: &str) -> Retained<NSImage> {
    // 맥 12부터 바뀐 이름(iconForContentType:)은 UTType이 필요하다. 이 호출은 확장자와 UTI 글을 그대로 받는다
    #[allow(deprecated)]
    let read = || NSWorkspace::sharedWorkspace().iconForFileType(&NSString::from_str(ty));
    STORE.with(|s| {
        let mut s = s.borrow_mut();
        if s.live.is_none() {
            return read();
        }
        if let Some(img) = s.types.get(ty) {
            return img.clone();
        }
        s.make_room();
        let img = read();
        s.types.insert(ty.to_string(), img.clone());
        img
    })
}

/// 폴더인지 모르는 경로(검색 결과, 최근 위치)에서, 아이콘을 읽는 동안 보일 종류를 이름으로 짐작한다: 확장자가 없으면 폴더
pub fn looks_like_folder(path: &str) -> bool {
    let name = sakadu::util::file_name(path);
    !name.trim_start_matches('.').contains('.')
}
