//! Genel kısayol kancaları. Olaylar pencereye `PostMessageW` ile iletilir.
use ac_core::settings::Binding;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::thread::JoinHandle;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetMessageW, HC_ACTION, HHOOK, KBDLLHOOKSTRUCT, MSG, MSLLHOOKSTRUCT,
    PostMessageW, PostThreadMessageW, SetWindowsHookExW, UnhookWindowsHookEx, WH_KEYBOARD_LL,
    WH_MOUSE_LL, WM_APP, WM_KEYDOWN, WM_KEYUP, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_QUIT,
    WM_SYSKEYDOWN, WM_SYSKEYUP, WM_XBUTTONDOWN, WM_XBUTTONUP,
};

/// C++ motorundaki `kInjectMarker` ile aynı: kendi tıklamalarımız yok sayılır.
const INJECT_MARKER: usize = 0x4143_4C4B;
/// Kanca iş parçacığına: `wparam` 1 ise fare kancasını kur, 0 ise kaldır.
const SET_MOUSE: u32 = WM_APP;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RawInput {
    Down(Binding),
    Up(Binding),
}

static TARGET: AtomicIsize = AtomicIsize::new(0);
static MESSAGE: AtomicU32 = AtomicU32::new(0);
/// Yalnızca izlenen tuşlar arayüzü uyandırır; yakalama sırasında hepsi iletilir.
static FORWARD_ALL: AtomicBool = AtomicBool::new(true);
static WATCHED: [AtomicU32; 3] = [const { AtomicU32::new(UNUSED) }; 3];
const UNUSED: u32 = u32::MAX;

fn code_of(input: RawInput) -> u32 {
    let (RawInput::Down(binding) | RawInput::Up(binding)) = input;
    encode(RawInput::Up(binding)) as u32
}

fn wanted(input: RawInput, all: bool, watched: &[u32]) -> bool {
    all || watched.contains(&code_of(input))
}

pub fn watch(all: bool, bindings: [Option<Binding>; 3]) {
    for (slot, binding) in WATCHED.iter().zip(bindings) {
        let code = binding.map_or(UNUSED, |b| code_of(RawInput::Up(b)));
        slot.store(code, Ordering::Relaxed);
    }
    FORWARD_ALL.store(all, Ordering::Relaxed);
}

pub fn encode(input: RawInput) -> usize {
    let (binding, down) = match input {
        RawInput::Down(b) => (b, 1),
        RawInput::Up(b) => (b, 0),
    };
    let (kind, vk) = match binding {
        Binding::Key(vk) => (0, vk),
        Binding::Middle => (1, 0),
        Binding::X1 => (2, 0),
        Binding::X2 => (3, 0),
    };
    (down << 24) | (kind << 16) | usize::from(vk)
}

pub fn decode(value: usize) -> RawInput {
    let binding = match (value >> 16) & 0xFF {
        1 => Binding::Middle,
        2 => Binding::X1,
        3 => Binding::X2,
        _ => Binding::Key(value as u16),
    };
    if value >> 24 == 1 {
        RawInput::Down(binding)
    } else {
        RawInput::Up(binding)
    }
}

pub fn translate(message: u32, code: u16, extra: usize) -> Option<RawInput> {
    if extra == INJECT_MARKER {
        return None;
    }
    let side = || match code {
        1 => Some(Binding::X1),
        2 => Some(Binding::X2),
        _ => None,
    };
    match message {
        WM_KEYDOWN | WM_SYSKEYDOWN => Some(RawInput::Down(Binding::Key(code))),
        WM_KEYUP | WM_SYSKEYUP => Some(RawInput::Up(Binding::Key(code))),
        WM_MBUTTONDOWN => Some(RawInput::Down(Binding::Middle)),
        WM_MBUTTONUP => Some(RawInput::Up(Binding::Middle)),
        WM_XBUTTONDOWN => side().map(RawInput::Down),
        WM_XBUTTONUP => side().map(RawInput::Up),
        _ => None,
    }
}

fn forward(message: WPARAM, code: u16, extra: usize) {
    if let Some(input) = translate(message as u32, code, extra) {
        let watched = WATCHED.each_ref().map(|w| w.load(Ordering::Relaxed));
        if !wanted(input, FORWARD_ALL.load(Ordering::Relaxed), &watched) {
            return;
        }
        let window = TARGET.load(Ordering::Relaxed) as HWND;
        // SAFETY: pencere kapanmışsa çağrı yalnızca başarısız olur.
        unsafe { PostMessageW(window, MESSAGE.load(Ordering::Relaxed), encode(input), 0) };
    }
}

unsafe extern "system" fn keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: HC_ACTION ile `lparam` geçerli bir KBDLLHOOKSTRUCT gösterir.
        let data = unsafe { &*(lparam as *const KBDLLHOOKSTRUCT) };
        forward(wparam, data.vkCode as u16, data.dwExtraInfo);
    }
    // SAFETY: argümanlar Windows'tan geldiği gibi aktarılıyor.
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
}

unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: HC_ACTION ile `lparam` geçerli bir MSLLHOOKSTRUCT gösterir.
        let data = unsafe { &*(lparam as *const MSLLHOOKSTRUCT) };
        forward(wparam, (data.mouseData >> 16) as u16, data.dwExtraInfo);
    }
    // SAFETY: argümanlar Windows'tan geldiği gibi aktarılıyor.
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
}

pub struct Hooks {
    thread_id: u32,
    thread: Option<JoinHandle<()>>,
}

fn run_hook_thread(ready: Sender<std::io::Result<u32>>) {
    // SAFETY: geri çağrılar doğru imzalı; kancalar aynı iş parçacığında
    // kurulup kaldırılıyor ve mesaj döngüsü onları besliyor.
    unsafe {
        let module = std::ptr::null_mut();
        let keyboard = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), module, 0);
        if keyboard.is_null() {
            let _ = ready.send(Err(std::io::Error::last_os_error()));
            return;
        }
        let _ = ready.send(Ok(GetCurrentThreadId()));
        let mut mouse: HHOOK = std::ptr::null_mut();
        let mut message: MSG = std::mem::zeroed();
        while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {
            if message.message != SET_MOUSE {
                continue;
            }
            if message.wParam == 1 && mouse.is_null() {
                mouse = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), module, 0);
            } else if message.wParam == 0 && !mouse.is_null() {
                UnhookWindowsHookEx(mouse);
                mouse = std::ptr::null_mut();
            }
        }
        if !mouse.is_null() {
            UnhookWindowsHookEx(mouse);
        }
        UnhookWindowsHookEx(keyboard);
    }
}

pub fn install(window: HWND, message: u32) -> std::io::Result<Hooks> {
    TARGET.store(window as isize, Ordering::Relaxed);
    MESSAGE.store(message, Ordering::Relaxed);
    let (ready_tx, ready_rx) = channel();
    let thread = std::thread::spawn(move || run_hook_thread(ready_tx));
    let thread_id = ready_rx.recv().map_err(std::io::Error::other)??;
    Ok(Hooks {
        thread_id,
        thread: Some(thread),
    })
}

impl Hooks {
    pub fn set_mouse(&self, wanted: bool) {
        // SAFETY: kimlik, mesaj döngüsü çalışan kendi iş parçacığımıza ait.
        unsafe { PostThreadMessageW(self.thread_id, SET_MOUSE, usize::from(wanted), 0) };
    }
}

impl Drop for Hooks {
    fn drop(&mut self) {
        // SAFETY: kimlik, mesaj döngüsü çalışan kendi iş parçacığımıza ait.
        let posted = unsafe { PostThreadMessageW(self.thread_id, WM_QUIT, 0, 0) } != 0;
        if let Some(thread) = self.thread.take()
            && posted
        {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translates_and_ignores_own_events() {
        let f6 = Binding::Key(0x75);
        assert_eq!(translate(WM_SYSKEYDOWN, 0x75, 0), Some(RawInput::Down(f6)));
        assert_eq!(
            translate(WM_XBUTTONUP, 1, 0),
            Some(RawInput::Up(Binding::X1))
        );
        assert_eq!(translate(WM_KEYDOWN, 0x75, INJECT_MARKER), None);
        assert_eq!(translate(0x0201, 0, 0), None); // sol tık
    }

    #[test]
    fn only_watched_keys_wake_the_ui() {
        let f6 = Binding::Key(0x75);
        let watched = [code_of(RawInput::Up(f6)), UNUSED];
        assert!(wanted(RawInput::Down(f6), false, &watched));
        assert!(wanted(RawInput::Up(f6), false, &watched));
        assert!(!wanted(RawInput::Down(Binding::Key(0x57)), false, &watched));
        assert!(!wanted(RawInput::Down(Binding::X1), false, &watched));
        assert!(wanted(RawInput::Down(Binding::X1), true, &watched));
    }

    #[test]
    fn message_encoding_round_trips() {
        for binding in [
            Binding::Key(0x75),
            Binding::Middle,
            Binding::X1,
            Binding::X2,
        ] {
            for input in [RawInput::Down(binding), RawInput::Up(binding)] {
                assert_eq!(decode(encode(input)), input);
            }
        }
    }
}
