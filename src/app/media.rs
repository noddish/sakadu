//! 훑어보기의 동영상·소리 (Space). Windows에 들어 있는 Media Foundation 미디어 엔진으로 튼다.
//! 엔진은 파일마다 따로 띄운 재생 스레드가 만들고 부른다: 그래픽 카드로 풀고(D3D11. 안 되면 CPU로), 새 장면이 나오면
//! 창에 보일 크기로 받아(BGRA) 함께 쓰는 자리에 두고 본 창에 알린다(WM_APP_MEDIA). 훑어보기 창은 그릴 때 그것을 비트맵으로 올린다.
//! 고른 파일이 바뀌거나 창을 닫으면 Player가 버려지며 스레드에 멈추라고 알린다 (엔진은 스레드가 끈다).
//! 열면 바로 소리와 함께 틀고(맥의 훑어보기처럼), 끝나면 마지막 장면에서 멈춘다. 음소거는 이번 실행 동안 기억한다 (quick_look.rs).
//! 열지 못한 파일(코덱이 없는 HEVC 등)은 셸 썸네일로 넘어간다 (preview.rs).
//! Media Foundation(mfplat.dll)은 처음 틀 때 불러온다: 미디어 기능 팩이 없는 Windows N에도 사카두는 뜨고, 재생만 썸네일로 넘어간다.

use super::*;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
    D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, D3D11_USAGE_STAGING, D3D11CreateDevice,
    ID3D11Device, ID3D11DeviceContext, ID3D11Multithread, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Imaging::{CLSID_WICImagingFactory, GUID_WICPixelFormat32bppBGRA, IWICBitmap, IWICImagingFactory, WICBitmapCacheOnLoad, WICBitmapLockRead, WICRect};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows::core::{BSTR, HRESULT, Interface, implement, s};

/// 미디어 엔진으로 트는 형식. 열지 못하면 셸 썸네일로 넘어간다 (ts는 TypeScript와 겹쳐 넣지 않는다)
pub(super) const MEDIA_EXTS: &[&str] = &[
    "mp4", "m4v", "mov", "wmv", "asf", "avi", "mkv", "webm", "3gp", "3g2", "mts", "m2ts", "mpg", "mpeg", "mp3", "m4a", "aac", "wav", "wma", "flac", "ogg",
    "opus",
];

/// 조작 막대의 높이와 그 위 여백 (DIP)
const BAR_H: f32 = 40.0;
const BAR_GAP: f32 = 8.0;
/// 재생·음소거 단추
const BTN: f32 = 32.0;
/// 시각 글자 자리 (h:mm:ss까지)
const TIME_W: f32 = 56.0;
/// 소리 파일의 앨범 그림 크기 상한 (DIP)
const ART_MAX: f32 = 320.0;
/// 받을 장면의 긴 변 상한 (픽셀): 아주 큰 창에서는 이보다 작게 받아 늘린다
const FRAME_MAX: u32 = 3840;

const G_PLAY: u16 = 0xE768;
const G_PAUSE: u16 = 0xE769;
const G_VOLUME: u16 = 0xE767;
const G_MUTE: u16 = 0xE74F;

pub(super) fn is_media_ext(ext: &str) -> bool {
    MEDIA_EXTS.contains(&ext)
}

/// 재생 스레드에 보내는 일. 엔진이 보낸 알림(Event)도 같은 길로 받는다
pub(super) enum Cmd {
    /// 멈췄거나 끝났으면 틀고, 틀고 있으면 멈춘다
    Toggle,
    Pause,
    /// 이 시각(초)으로 간다
    Seek(f64),
    Mute(bool),
    /// 장면을 받을 크기 (픽셀)
    Size(u32, u32),
    Event(u32),
    Stop,
}

/// 여는 방식
#[derive(Clone, Copy, Debug)]
pub(super) struct Opts {
    pub(super) muted: bool,
    /// 열자마자 튼다. 훑어보기 창이 숨어 있으면(본 창을 내렸다) false: 멈춘 채 첫 장면만 준비한다
    pub(super) play: bool,
}

/// 재생 스레드가 알려 주는 지금 상태
#[derive(Clone, Copy, Default, Debug)]
pub(super) struct State {
    /// 길이·크기를 읽었다
    pub(super) ready: bool,
    /// 열지 못했다 (코덱이 없거나 망가진 파일)
    pub(super) failed: bool,
    /// 길이(초). 모르면 0
    pub(super) duration: f64,
    pub(super) time: f64,
    pub(super) paused: bool,
    /// 동영상이면 저장된 가로×세로 (픽셀). 소리만이면 None
    pub(super) video: Option<(u32, u32)>,
    /// 화면에 보일 비율 (가로, 세로). 픽셀이 정사각형이 아닌 동영상은 video와 다르다
    pub(super) aspect: (u32, u32),
    pub(super) muted: bool,
}

struct Frame {
    w: u32,
    h: u32,
    pixels: Vec<u8>,
    /// 새 장면마다 늘린다 (0이면 아직 없다)
    serial: u64,
}

struct Shared {
    state: Mutex<State>,
    frame: Mutex<Frame>,
    /// 본 창에 알림을 보내 두었다 (본 창이 받기 전에는 또 보내지 않는다)
    posted: AtomicBool,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// 파일 하나를 트는 재생기. 버리면 재생 스레드가 엔진을 끄고 끝난다
pub(super) struct Player {
    tx: Sender<Cmd>,
    shared: Arc<Shared>,
    /// 이 재생기의 번호 (그리기 판의 동영상 비트맵이 어느 재생기의 것인지 가린다)
    pub(super) id: u64,
    /// 마지막으로 비트맵에 올린 장면 번호
    shown: Cell<u64>,
    /// 재생 스레드에 알린 장면 크기 (픽셀)
    size: Cell<(u32, u32)>,
    /// 진행 막대를 누르거나 끄는 동안(그리고 엔진이 그 자리에 갈 때까지) 보일 시각
    scrub: Cell<Option<f64>>,
    /// 진행 막대를 놓은 때
    released: Cell<Option<std::time::Instant>>,
}

impl Player {
    /// 재생 스레드를 띄운다. 상태가 바뀌거나 새 장면이 나오면 owner에 WM_APP_MEDIA(wparam = seq)를 보낸다
    pub(super) fn start(owner: HWND, seq: u64, path: String, opts: Opts) -> Player {
        let (tx, rx) = mpsc::channel();
        let shared = Arc::new(Shared {
            state: Mutex::new(State { muted: opts.muted, paused: true, ..Default::default() }),
            frame: Mutex::new(Frame { w: 0, h: 0, pixels: Vec::new(), serial: 0 }),
            posted: AtomicBool::new(false),
        });
        let owner = shell::SendHwnd(owner);
        let (events, worker_shared) = (tx.clone(), shared.clone());
        std::thread::spawn(move || run(owner, seq, &path, opts, rx, events, worker_shared));
        Player {
            tx,
            shared,
            id: preview::next_seq(),
            shown: Cell::new(0),
            size: Cell::new((0, 0)),
            scrub: Cell::new(None),
            released: Cell::new(None),
        }
    }

    /// 진행 막대를 누르거나 끌었다: 그 시각을 바로 보이고 엔진을 그리로 보낸다
    pub(super) fn scrub_to(&self, t: f64) {
        self.scrub.set(Some(t));
        self.released.set(None);
        self.send(Cmd::Seek(t));
    }

    /// 진행 막대를 놓았다
    pub(super) fn release_scrub(&self) {
        if self.scrub.get().is_some() {
            self.released.set(Some(std::time::Instant::now()));
        }
    }

    /// 놓은 뒤 엔진이 그 자리에 왔거나(0.5초 안) 1초가 지났으면 엔진의 시각을 다시 보인다
    pub(super) fn settle_scrub(&self, time: f64) {
        if let (Some(t), Some(at)) = (self.scrub.get(), self.released.get())
            && ((time - t).abs() < 0.5 || at.elapsed() > Duration::from_secs(1))
        {
            self.scrub.set(None);
            self.released.set(None);
        }
    }

    pub(super) fn send(&self, c: Cmd) {
        let _ = self.tx.send(c);
    }

    pub(super) fn state(&self) -> State {
        *lock(&self.shared.state)
    }

    /// 본 창이 알림을 받았다: 다음 변화부터 다시 알린다
    pub(super) fn ack(&self) {
        self.shared.posted.store(false, Ordering::Release);
    }

    /// 보일 크기가 바뀌었으면 재생 스레드에 알린다
    fn want(&self, size: (u32, u32)) {
        if self.size.get() != size {
            self.size.set(size);
            self.send(Cmd::Size(size.0, size.1));
        }
    }

    /// 새 장면이 있으면(또는 그리기 판이 비트맵을 잃었으면) 그리기 판에 올린다
    fn upload(&self, gfx: &mut Gfx) {
        let f = lock(&self.shared.frame);
        if f.serial == 0 || (f.serial == self.shown.get() && gfx.has_video(self.id)) {
            return;
        }
        if gfx.set_video(self.id, f.w, f.h, &f.pixels) {
            self.shown.set(f.serial);
        }
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.send(Cmd::Stop);
    }
}

/// 엔진이 보내는 알림을 재생 스레드의 일 대기열로 넘긴다 (엔진의 스레드에서 불린다)
#[implement(IMFMediaEngineNotify)]
struct Notify(Sender<Cmd>);

impl IMFMediaEngineNotify_Impl for Notify_Impl {
    fn EventNotify(&self, event: u32, _param1: usize, _param2: u32) -> windows::core::Result<()> {
        let _ = self.0.send(Cmd::Event(event));
        Ok(())
    }
}

type FarProc = unsafe extern "system" fn() -> isize;
type StartupFn = unsafe extern "system" fn(u32, u32) -> HRESULT;
type CreateAttributesFn = unsafe extern "system" fn(*mut *mut c_void, u32) -> HRESULT;
type CreateDxgiManagerFn = unsafe extern "system" fn(*mut u32, *mut *mut c_void) -> HRESULT;

/// 엔진을 만들 때 쓰는 Media Foundation 함수. 실행 파일이 mfplat.dll을 직접 가져오면 그것이 없는 Windows N
/// (미디어 기능 팩을 깔지 않은)에서는 사카두가 아예 뜨지 않아, 시스템 폴더에서 불러와 쓴다 (엔진 자체는 COM으로 만든다)
struct Mf {
    create_attributes: CreateAttributesFn,
    create_dxgi_manager: CreateDxgiManagerFn,
}

/// Media Foundation을 불러와 켠다 (프로세스에 한 번, 끄거나 놓지 않는다). 없거나 켜지 못했으면 None
fn mf() -> Option<&'static Mf> {
    static MF: std::sync::OnceLock<Option<Mf>> = std::sync::OnceLock::new();
    MF.get_or_init(|| unsafe {
        let lib = LoadLibraryExW(w!("mfplat.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
        let startup = std::mem::transmute::<FarProc, StartupFn>(GetProcAddress(lib, s!("MFStartup"))?);
        let mf = Mf {
            create_attributes: std::mem::transmute::<FarProc, CreateAttributesFn>(GetProcAddress(lib, s!("MFCreateAttributes"))?),
            create_dxgi_manager: std::mem::transmute::<FarProc, CreateDxgiManagerFn>(GetProcAddress(lib, s!("MFCreateDXGIDeviceManager"))?),
        };
        startup(MF_VERSION, MFSTARTUP_LITE).ok().ok()?;
        Some(mf)
    })
    .as_ref()
}

/// 장면을 받아 둘 곳: 그래픽 카드의 그림(그다음 CPU로 읽을 사본) 또는 WIC 비트맵
enum Out {
    Gpu { w: u32, h: u32, tex: ID3D11Texture2D, stage: ID3D11Texture2D },
    Cpu { w: u32, h: u32, bmp: IWICBitmap },
}

impl Out {
    fn size(&self) -> (u32, u32) {
        match self {
            Out::Gpu { w, h, .. } | Out::Cpu { w, h, .. } => (*w, *h),
        }
    }
}

struct Engine {
    engine: IMFMediaEngine,
    /// 그래픽 카드로 풀 때의 장치. 만들지 못했으면 None (CPU로 푼다)
    d3d: Option<(ID3D11Device, ID3D11DeviceContext)>,
    wic: Option<IWICImagingFactory>,
    out: Option<Out>,
}

/// 그래픽 카드로 풀 장치와 엔진에 넘길 관리자. 하드웨어 장치를 만들지 못하면 None
fn make_d3d(mf: &Mf) -> Option<(ID3D11Device, ID3D11DeviceContext, IMFDXGIDeviceManager)> {
    unsafe {
        let (mut dev, mut ctx) = (None, None);
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_VIDEO_SUPPORT | D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut dev),
            None,
            Some(&mut ctx),
        )
        .ok()?;
        let (dev, ctx) = (dev?, ctx?);
        // 엔진이 자기 스레드에서도 같은 장치를 쓴다
        let _ = ctx.cast::<ID3D11Multithread>().ok()?.SetMultithreadProtected(true);
        let (mut token, mut raw) = (0u32, std::ptr::null_mut());
        (mf.create_dxgi_manager)(&mut token, &mut raw).ok().ok()?;
        if raw.is_null() {
            return None;
        }
        let mgr = IMFDXGIDeviceManager::from_raw(raw);
        mgr.ResetDevice(&dev, token).ok()?;
        Some((dev, ctx, mgr))
    }
}

impl Engine {
    fn new(mf: &Mf, path: &str, opts: Opts, events: Sender<Cmd>) -> windows::core::Result<Engine> {
        unsafe {
            let factory: IMFMediaEngineClassFactory = CoCreateInstance(&CLSID_MFMediaEngineClassFactory, None, CLSCTX_INPROC_SERVER)?;
            let mut raw = std::ptr::null_mut();
            (mf.create_attributes)(&mut raw, 3).ok()?;
            if raw.is_null() {
                return Err(windows::core::Error::empty());
            }
            let attr = IMFAttributes::from_raw(raw);
            let notify: IMFMediaEngineNotify = Notify(events).into();
            attr.SetUnknown(&MF_MEDIA_ENGINE_CALLBACK, &notify)?;
            attr.SetUINT32(&MF_MEDIA_ENGINE_VIDEO_OUTPUT_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM.0 as u32)?;
            let d3d = make_d3d(mf);
            if let Some((_, _, mgr)) = &d3d {
                attr.SetUnknown(&MF_MEDIA_ENGINE_DXGI_MANAGER, mgr)?;
            }
            let engine = factory.CreateInstance(0, &attr)?;
            engine.SetMuted(opts.muted)?;
            engine.SetSource(&BSTR::from(path))?;
            if opts.play {
                engine.Play()?;
            } else {
                engine.Load()?;
            }
            crate::diag::log(|| format!("media: open (gpu = {})", d3d.is_some()));
            let wic = if d3d.is_none() { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok() } else { None };
            Ok(Engine { engine, d3d: d3d.map(|(dev, ctx, _)| (dev, ctx)), wic, out: None })
        }
    }

    /// 지금 장면을 w×h로 받아 frame에 둔다. 받았으면 true
    fn transfer(&mut self, (w, h): (u32, u32), frame: &Mutex<Frame>) -> bool {
        if self.out.as_ref().is_none_or(|o| o.size() != (w, h)) {
            self.out = self.make_out(w, h);
        }
        let Some(out) = &self.out else { return false };
        let dst = RECT { left: 0, top: 0, right: w as i32, bottom: h as i32 };
        let black = MFARGB { rgbBlue: 0, rgbGreen: 0, rgbRed: 0, rgbAlpha: 255 };
        let row = w as usize * 4;
        unsafe {
            match out {
                Out::Gpu { tex, stage, .. } => {
                    let Some((_, ctx)) = &self.d3d else { return false };
                    if self.engine.TransferVideoFrame(tex, None, &dst, Some(&black)).is_err() {
                        return false;
                    }
                    ctx.CopyResource(stage, tex);
                    let mut m = D3D11_MAPPED_SUBRESOURCE::default();
                    if ctx.Map(stage, 0, D3D11_MAP_READ, 0, Some(&mut m)).is_err() {
                        return false;
                    }
                    copy_rows(frame, w, h, m.pData as *const u8, m.RowPitch as usize, row);
                    ctx.Unmap(stage, 0);
                }
                Out::Cpu { bmp, .. } => {
                    if self.engine.TransferVideoFrame(bmp, None, &dst, Some(&black)).is_err() {
                        return false;
                    }
                    let Ok(l) = bmp.Lock(&WICRect { X: 0, Y: 0, Width: w as i32, Height: h as i32 }, WICBitmapLockRead.0 as u32) else { return false };
                    let (mut size, mut p) = (0u32, std::ptr::null_mut());
                    let Ok(stride) = l.GetStride() else { return false };
                    if l.GetDataPointer(&mut size, &mut p).is_err() || (size as usize) < stride as usize * (h as usize - 1) + row {
                        return false;
                    }
                    copy_rows(frame, w, h, p, stride as usize, row);
                }
            }
        }
        true
    }

    fn make_out(&self, w: u32, h: u32) -> Option<Out> {
        unsafe {
            if let Some((dev, _)) = &self.d3d {
                let mut desc = D3D11_TEXTURE2D_DESC {
                    Width: w,
                    Height: h,
                    MipLevels: 1,
                    ArraySize: 1,
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    Usage: D3D11_USAGE_DEFAULT,
                    BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
                    CPUAccessFlags: 0,
                    MiscFlags: 0,
                };
                let mut tex = None;
                dev.CreateTexture2D(&desc, None, Some(&mut tex)).ok()?;
                desc.Usage = D3D11_USAGE_STAGING;
                desc.BindFlags = 0;
                desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
                let mut stage = None;
                dev.CreateTexture2D(&desc, None, Some(&mut stage)).ok()?;
                return Some(Out::Gpu { w, h, tex: tex?, stage: stage? });
            }
            let bmp = self.wic.as_ref()?.CreateBitmap(w, h, &GUID_WICPixelFormat32bppBGRA, WICBitmapCacheOnLoad).ok()?;
            Some(Out::Cpu { w, h, bmp })
        }
    }

    /// 새 장면이 나왔는지 (OnVideoStreamTick이 S_OK). 감싼 함수는 S_FALSE(새 장면 없음)도 성공으로 돌려줘 직접 부른다
    fn new_frame(&self) -> bool {
        let mut pts = 0i64;
        let hr = unsafe { (Interface::vtable(&self.engine).OnVideoStreamTick)(Interface::as_raw(&self.engine), &mut pts) };
        hr == S_OK
    }

    /// 길이·크기를 상태에 옮긴다
    fn read_meta(&self, s: &mut State) {
        unsafe {
            s.ready = true;
            s.duration = finite(self.engine.GetDuration());
            s.video = None;
            if self.engine.HasVideo().as_bool() {
                let (mut w, mut h) = (0u32, 0u32);
                if self.engine.GetNativeVideoSize(Some(&mut w), Some(&mut h)).is_ok() && w > 0 && h > 0 {
                    s.video = Some((w, h));
                    let (mut ax, mut ay) = (0u32, 0u32);
                    s.aspect = if self.engine.GetVideoAspectRatio(Some(&mut ax), Some(&mut ay)).is_ok() && ax > 0 && ay > 0 { (ax, ay) } else { (w, h) };
                }
            }
        }
    }
}

/// 받은 장면을 줄마다 frame에 옮긴다 (줄 끝 여백 없이)
fn copy_rows(frame: &Mutex<Frame>, w: u32, h: u32, src: *const u8, pitch: usize, row: usize) {
    let mut f = lock(frame);
    f.pixels.resize(row * h as usize, 0);
    for y in 0..h as usize {
        let line = unsafe { std::slice::from_raw_parts(src.add(y * pitch), row) };
        f.pixels[y * row..(y + 1) * row].copy_from_slice(line);
    }
    f.w = w;
    f.h = h;
    f.serial += 1;
}

/// 길이를 모르면 엔진이 NaN이나 무한대를 준다
fn finite(v: f64) -> f64 {
    if v.is_finite() && v > 0.0 { v } else { 0.0 }
}

/// 재생 스레드: 엔진을 만들고, 일과 알림을 받아 처리하며, 새 장면을 받아 둔다. Stop이 오면 엔진을 끄고 끝난다
fn run(owner: shell::SendHwnd, seq: u64, path: &str, opts: Opts, rx: Receiver<Cmd>, events: Sender<Cmd>, shared: Arc<Shared>) {
    let _com = shell::ComInit::mta();
    let notify = || {
        if !shared.posted.swap(true, Ordering::AcqRel) {
            unsafe {
                let _ = PostMessageW(Some(owner.get()), crate::WM_APP_MEDIA, WPARAM(seq as usize), LPARAM(0));
            }
        }
    };
    let opened = match mf() {
        Some(mf) => Engine::new(mf, path, opts, events),
        None => Err(windows::core::Error::empty()),
    };
    let mut e = match opened {
        Ok(e) => e,
        Err(err) => {
            crate::diag::log(|| format!("media: engine failed {err}"));
            lock(&shared.state).failed = true;
            notify();
            return;
        }
    };
    let mut want = (0u32, 0u32);
    // 멈춰 있어도 지금 장면을 다시 받아야 할 때 (크기를 바꿨거나 첫 장면·옮겨 간 자리가 준비됐다)
    let mut force = false;
    'run: loop {
        let (video, playing) = {
            let s = lock(&shared.state);
            (s.video.is_some(), !s.paused)
        };
        // 틀고 있는 동영상은 장면을 놓치지 않게 자주 깨고, 그 밖에는 시각만 가끔 맞춘다
        let wait = Duration::from_millis(if video && playing { 5 } else if playing { 100 } else { 500 });
        let mut cmds = Vec::new();
        match rx.recv_timeout(wait) {
            Ok(c) => cmds.push(c),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        cmds.extend(rx.try_iter());
        let mut changed = false;
        for c in cmds {
            let eng = &e.engine;
            unsafe {
                match c {
                    Cmd::Stop => break 'run,
                    Cmd::Toggle => {
                        let _ = if eng.IsPaused().as_bool() || eng.IsEnded().as_bool() { eng.Play() } else { eng.Pause() };
                    }
                    Cmd::Pause => {
                        let _ = eng.Pause();
                    }
                    Cmd::Seek(t) => {
                        let _ = eng.SetCurrentTime(t.max(0.0));
                    }
                    Cmd::Mute(m) => {
                        let _ = eng.SetMuted(m);
                        lock(&shared.state).muted = m;
                        changed = true;
                    }
                    Cmd::Size(w, h) => {
                        want = (w, h);
                        force = true;
                    }
                    Cmd::Event(ev) => match MF_MEDIA_ENGINE_EVENT(ev as i32) {
                        MF_MEDIA_ENGINE_EVENT_LOADEDMETADATA | MF_MEDIA_ENGINE_EVENT_FORMATCHANGE => {
                            let mut s = lock(&shared.state);
                            e.read_meta(&mut s);
                            crate::diag::log(|| format!("media: {:?} {:.3}s", s.video, s.duration));
                            changed = true;
                        }
                        MF_MEDIA_ENGINE_EVENT_DURATIONCHANGE => {
                            lock(&shared.state).duration = finite(eng.GetDuration());
                            changed = true;
                        }
                        MF_MEDIA_ENGINE_EVENT_ERROR => {
                            let code = eng.GetError().ok().map(|er| (er.GetErrorCode(), er.GetExtendedErrorCode()));
                            crate::diag::log(|| format!("media: error {code:?}"));
                            lock(&shared.state).failed = true;
                            changed = true;
                        }
                        MF_MEDIA_ENGINE_EVENT_FIRSTFRAMEREADY | MF_MEDIA_ENGINE_EVENT_SEEKED => {
                            force = true;
                            changed = true;
                        }
                        MF_MEDIA_ENGINE_EVENT_PLAYING | MF_MEDIA_ENGINE_EVENT_PAUSE | MF_MEDIA_ENGINE_EVENT_ENDED => changed = true,
                        _ => {}
                    },
                }
            }
        }
        let (video, failed) = {
            let s = lock(&shared.state);
            (s.video.is_some(), s.failed)
        };
        if failed {
            // 본 창이 이 재생기를 버리고 썸네일로 넘어간다 (Stop을 기다린다)
            if changed {
                notify();
            }
            continue;
        }
        if video && want.0 > 0 && (e.new_frame() || std::mem::take(&mut force)) && e.transfer(want, &shared.frame) {
            changed = true;
        }
        let (time, paused) = unsafe { (e.engine.GetCurrentTime(), e.engine.IsPaused().as_bool() || e.engine.IsEnded().as_bool()) };
        {
            let mut s = lock(&shared.state);
            // 소리만 틀 때는 시각이 0.2초 넘게 바뀌면 다시 그린다 (진행 막대·시각 글자)
            if (time - s.time).abs() >= 0.2 || s.paused != paused {
                changed = true;
            }
            if changed {
                s.time = time;
                s.paused = paused;
            }
        }
        if changed {
            notify();
        }
    }
    unsafe {
        let _ = e.engine.Shutdown();
    }
    crate::diag::log(|| "media: stop".to_string());
}

// ---------- 그리기 ----------

/// 조작 막대의 자리들 (훑어보기 창의 DIP)
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Bar {
    /// 막대 위의 내용 자리 (동영상·앨범 그림)
    pub(super) stage: R,
    pub(super) strip: R,
    pub(super) play: R,
    pub(super) elapsed: R,
    /// 진행 막대 (누르는 자리는 strip 높이만큼)
    pub(super) track: R,
    pub(super) total: R,
    pub(super) mute: R,
}

pub(super) fn bar(body: R) -> Bar {
    let strip = R::new(body.l, body.b - BAR_H, body.r, body.b);
    let stage = R::new(body.l, body.t, body.r, (strip.t - BAR_GAP).max(body.t));
    let (top, bottom) = (strip.t + (BAR_H - BTN) / 2.0, strip.t + (BAR_H + BTN) / 2.0);
    let play = R::new(strip.l + 4.0, top, strip.l + 4.0 + BTN, bottom);
    let mute = R::new(strip.r - 4.0 - BTN, top, strip.r - 4.0, bottom);
    let elapsed = R::new(play.r + 8.0, strip.t, play.r + 8.0 + TIME_W, strip.b);
    let total = R::new(mute.l - 8.0 - TIME_W, strip.t, mute.l - 8.0, strip.b);
    let mid = (strip.t + strip.b) / 2.0;
    let track = R::new(elapsed.r + 8.0, mid - 2.0, (total.l - 8.0).max(elapsed.r + 8.0), mid + 2.0);
    Bar { stage, strip, play, elapsed, track, total, mute }
}

/// 진행 막대 위의 x가 가리키는 시각 (초)
pub(super) fn time_at(track: R, x: f32, duration: f64) -> f64 {
    if track.w() <= 0.0 {
        return 0.0;
    }
    (((x - track.l) / track.w()).clamp(0.0, 1.0) as f64) * duration
}

/// w×h 그림을 r 안에 비율을 지켜 가운데에 (키우기도 한다)
pub(super) fn fit(r: R, w: f32, h: f32) -> R {
    if w <= 0.0 || h <= 0.0 || r.w() <= 0.0 || r.h() <= 0.0 {
        return R::new(r.l, r.t, r.l, r.t);
    }
    let k = (r.w() / w).min(r.h() / h);
    let (dw, dh) = (w * k, h * k);
    let (x, y) = ((r.l + r.r - dw) / 2.0, (r.t + r.b - dh) / 2.0);
    R::new(x.round(), y.round(), (x + dw).round(), (y + dh).round())
}

/// 받을 장면 크기 (픽셀): 보일 자리만큼, 저장된 크기와 FRAME_MAX보다 크게는 받지 않는다 (그보다 크면 그리기 판이 늘린다)
pub(super) fn frame_px(shown: R, scale: f32, native: (u32, u32)) -> (u32, u32) {
    let (w, h) = (shown.w() * scale, shown.h() * scale);
    if w < 1.0 || h < 1.0 {
        return (0, 0);
    }
    let k = (native.0 as f32 / w).min(native.1 as f32 / h).min(FRAME_MAX as f32 / w.max(h)).min(1.0);
    ((w * k).round().max(1.0) as u32, (h * k).round().max(1.0) as u32)
}

/// 시각 글자: 1:05, 1:02:03
pub(super) fn clock(secs: f64) -> String {
    let s = if secs.is_finite() && secs > 0.0 { secs as u64 } else { 0 };
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

/// 조작 막대에서 마우스가 올라간 곳
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum MediaHit {
    Play,
    Seek,
    Mute,
    /// 동영상 위: 누르면 틀기·멈추기
    Stage,
}

pub(super) fn hit(b: &Bar, x: f32, y: f32) -> Option<MediaHit> {
    if b.play.contains(x, y) {
        Some(MediaHit::Play)
    } else if b.mute.contains(x, y) {
        Some(MediaHit::Mute)
    } else if R::new(b.track.l - 6.0, b.strip.t, b.track.r + 6.0, b.strip.b).contains(x, y) {
        Some(MediaHit::Seek)
    } else if b.stage.contains(x, y) {
        Some(MediaHit::Stage)
    } else {
        None
    }
}

/// 동영상(또는 소리 파일의 앨범 그림)과 조작 막대를 그린다. image: 썸네일을 그리는 것 (없으면 요청하고 false)
pub(super) fn paint(gfx: &mut Gfx, p: &Player, c: &preview::BodyCtx, icon: i32, image: &mut dyn FnMut(&mut Gfx, R, u32, bool) -> bool) {
    let (t, body, scale, hover) = (&c.t, c.body, c.scale, c.media_hover);
    let st = p.state();
    let b = bar(body);
    if let Some(native) = st.video {
        let vr = fit(b.stage, st.aspect.0 as f32, st.aspect.1 as f32);
        p.want(frame_px(vr, scale, native));
        p.upload(gfx);
        gfx.fill(vr, Color { r: 0.0, g: 0.0, b: 0.0, a: 1.0 });
        gfx.draw_video(p.id, vr);
    } else if st.ready {
        // 소리 파일: 셸의 큰 그림 (앨범 그림, 없으면 종류의 큰 아이콘). 그것도 아직이면 작은 아이콘
        let side = b.stage.w().min(b.stage.h()).min(ART_MAX);
        let (cx, cy) = ((b.stage.l + b.stage.r) / 2.0, (b.stage.t + b.stage.b) / 2.0);
        let ar = R::new(cx - side / 2.0, cy - side / 2.0, cx + side / 2.0, cy + side / 2.0);
        if side > 0.0 && !image(gfx, ar, (side * scale).round() as u32, false) {
            gfx.icon(icon, R::new(cx - 16.0, cy - 16.0, cx + 16.0, cy + 16.0));
        }
    }
    // 조작 막대
    if t.high_contrast {
        gfx.stroke_round(b.strip.inset(0.5, 0.5), R_CTRL, t.border, 1.0);
    } else {
        gfx.fill_round(b.strip, R_CTRL, t.field);
    }
    let ink = if st.ready { t.text } else { t.faint };
    for (r, h) in [(b.play, MediaHit::Play), (b.mute, MediaHit::Mute)] {
        if st.ready && hover == Some(h) {
            gfx.fill_round(r, r.h() / 2.0, alpha(t.text, 0.1));
        }
    }
    gfx.glyph(if st.paused { G_PLAY } else { G_PAUSE }, b.play, false, ink);
    gfx.glyph(if st.muted { G_MUTE } else { G_VOLUME }, b.mute, false, ink);
    let now = p.scrub.get().unwrap_or(st.time);
    gfx.text(&clock(now), b.elapsed, Font::Meta, if st.ready { t.dim } else { t.faint });
    gfx.text(&clock(st.duration), b.total, Font::MetaRight, if st.ready { t.dim } else { t.faint });
    let tr = b.track;
    if tr.w() > 0.0 {
        gfx.fill_round(tr, tr.h() / 2.0, alpha(t.text, 0.16));
        if st.duration > 0.0 {
            let x = tr.l + tr.w() * (now / st.duration).clamp(0.0, 1.0) as f32;
            gfx.fill_round(R::new(tr.l, tr.t, x, tr.b), tr.h() / 2.0, t.accent);
            let k = if hover == Some(MediaHit::Seek) || p.scrub.get().is_some() { 7.0 } else { 5.0 };
            let mid = (tr.t + tr.b) / 2.0;
            gfx.fill_round(R::new(x - k, mid - k, x + k, mid + k), k, t.accent);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_reads_like_a_player() {
        assert_eq!(clock(0.0), "0:00");
        assert_eq!(clock(5.9), "0:05");
        assert_eq!(clock(65.0), "1:05");
        assert_eq!(clock(3723.0), "1:02:03");
        assert_eq!(clock(f64::NAN), "0:00");
        assert_eq!(clock(f64::INFINITY), "0:00");
    }

    #[test]
    fn bar_parts_stay_inside_and_in_order() {
        // 가장 작은 훑어보기 창(420 DIP)의 내용 폭에서도 진행 막대가 남는다
        for w in [380.0, 900.0, 2400.0] {
            let body = R::new(20.0, 72.0, 20.0 + w, 600.0);
            let b = bar(body);
            assert!(b.play.l >= body.l && b.mute.r <= body.r);
            assert!(b.play.r < b.elapsed.l && b.elapsed.r < b.track.l && b.track.r < b.total.l && b.total.r < b.mute.l);
            assert!(b.track.w() > 100.0, "{w}: {:?}", b.track);
            assert!(b.stage.b < b.strip.t && b.strip.b == body.b);
            assert_eq!(hit(&b, (b.play.l + b.play.r) / 2.0, (b.play.t + b.play.b) / 2.0), Some(MediaHit::Play));
            assert_eq!(hit(&b, (b.track.l + b.track.r) / 2.0, b.strip.t + 2.0), Some(MediaHit::Seek));
            assert_eq!(hit(&b, (b.stage.l + b.stage.r) / 2.0, (b.stage.t + b.stage.b) / 2.0), Some(MediaHit::Stage));
        }
    }

    #[test]
    fn seek_position_follows_the_track() {
        let tr = R::new(100.0, 0.0, 300.0, 4.0);
        assert_eq!(time_at(tr, 100.0, 60.0), 0.0);
        assert_eq!(time_at(tr, 200.0, 60.0), 30.0);
        assert_eq!(time_at(tr, 50.0, 60.0), 0.0);
        assert_eq!(time_at(tr, 400.0, 60.0), 60.0);
    }

    #[test]
    fn frames_are_fetched_at_shown_size_but_never_larger_than_the_file() {
        let r = fit(R::new(0.0, 0.0, 800.0, 800.0), 1920.0, 1080.0);
        assert_eq!((r.w(), r.h()), (800.0, 450.0));
        assert_eq!(r.t, 175.0);
        // 작게 보이면 보이는 만큼, 크게 보이면 저장된 크기까지만
        assert_eq!(frame_px(r, 1.0, (1920, 1080)), (800, 450));
        assert_eq!(frame_px(r, 1.5, (1920, 1080)), (1200, 675));
        assert_eq!(frame_px(r, 3.0, (1920, 1080)), (1920, 1080));
        assert_eq!(frame_px(r, 1.0, (640, 360)), (640, 360));
        // 아주 큰 화면에서도 긴 변은 FRAME_MAX까지
        let (w, h) = frame_px(R::new(0.0, 0.0, 4000.0, 2250.0), 2.0, (7680, 4320));
        assert!(w <= FRAME_MAX && h <= FRAME_MAX && w > h);
        assert_eq!(frame_px(R::new(0.0, 0.0, 0.0, 0.0), 1.0, (640, 360)), (0, 0));
    }

    #[test]
    fn typescript_is_not_media() {
        assert!(!is_media_ext("ts"));
        assert!(is_media_ext("mp4") && is_media_ext("mp3") && is_media_ext("mov"));
    }
}
