#![cfg(all(windows, target_arch = "x86_64"))]

mod atm;
mod iat;
mod vm;
mod ui;

use std::ffi::c_void;
use std::io::Write;
use std::sync::{Mutex, OnceLock};
use std::sync::atomic::{AtomicUsize, Ordering};

type Handle = *mut c_void;

const BUILD: u32 = 1794606036;
const INPUT_RVA: usize = 0x4BCB110;
const FRAME_RVA: usize = 0x3E85740;

#[link(name = "kernel32")]
unsafe extern "system" {
    pub(crate) fn GetModuleHandleW(name: *const u16) -> Handle;

    fn GetModuleHandleExW(
        flags: u32,
        name: *const u16,
        module: *mut Handle,
    ) -> i32;

    fn GetProcAddress(module: Handle, name: *const u8) -> usize;
    fn GetCurrentProcess() -> Handle;
    fn GetCurrentProcessId() -> u32;
    fn GetTickCount64() -> u64;

    fn ReadProcessMemory(
        process: Handle,
        address: *const c_void,
        buffer: *mut c_void,
        size: usize,
        read: *mut usize,
    ) -> i32;

    fn WriteProcessMemory(
        process: Handle,
        address: *mut c_void,
        buffer: *const c_void,
        size: usize,
        written: *mut usize,
    ) -> i32;

    fn CreateThread(
        attributes: Handle,
        stack: usize,
        entry: unsafe extern "system" fn(Handle) -> u32,
        parameter: Handle,
        flags: u32,
        id: *mut u32,
    ) -> Handle;

    fn CloseHandle(handle: Handle) -> i32;
    fn Sleep(ms: u32);
}

#[link(name = "user32")]
unsafe extern "system" {
    fn GetForegroundWindow() -> Handle;
    fn GetWindowThreadProcessId(window: Handle, pid: *mut u32) -> u32;
    fn GetAsyncKeyState(vk: i32) -> i16;
}

#[link(name = "minhook", kind = "static")]
unsafe extern "system" {
    fn MH_Initialize() -> i32;
    fn MH_CreateHook(
        target: Handle,
        detour: Handle,
        original: *mut Handle,
    ) -> i32;

    fn MH_EnableHook(target: Handle) -> i32;
    fn MH_DisableHook(target: Handle) -> i32;
}

static LOG_LOCK: Mutex<()> = Mutex::new(());

pub(crate) fn now() -> u64 {
    unsafe { GetTickCount64() }
}

pub(crate) fn log(message: &str) {
    let _guard = LOG_LOCK.lock().unwrap();

    let Ok(exe) = std::env::current_exe() else {
        return;
    };

    let Some(bin) = exe.parent() else { return; };
    let Some(home) = bin.parent() else { return; };

    let path = home.join("mods").join("BetterMoneyTransfer.log");

    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(file, "[{}] {}", now(), message);
    }
}

pub(crate) fn foreground() -> bool {
    unsafe {
        let window = GetForegroundWindow();
        let mut pid = 0;

        !window.is_null()
            && GetWindowThreadProcessId(window, &mut pid) != 0
            && pid == GetCurrentProcessId()
    }
}

pub(crate) fn arrows_down() -> bool {
    unsafe {
        GetAsyncKeyState(0x25) < 0
            || GetAsyncKeyState(0x27) < 0
    }
}

pub(crate) fn read<T: Copy + Default>(
    address: usize
) -> Option<T> {
    if !(0x10000..0x7FFFFFFEFFFF).contains(&address) {
        return None;
    }

    let mut value = T::default();
    let mut got = 0;

    let ok = unsafe {
        ReadProcessMemory(
            GetCurrentProcess(),
            address as *const c_void,
            (&mut value as *mut T).cast(),
            std::mem::size_of::<T>(),
            &mut got,
        )
    };

    if ok != 0 && got == std::mem::size_of::<T>() {
        Some(value)
    } else {
        None
    }
}

pub(crate) fn write(address: usize, value: u32) -> bool {
    let mut written = 0;

    unsafe {
        WriteProcessMemory(
            GetCurrentProcess(),
            address as Handle,
            (&value as *const u32).cast(),
            4,
            &mut written,
        ) != 0 && written == 4
    }
}

type Keyboard = extern "C" fn(
    u32, u16, u8, i32, i32, i32, i32
);

pub(crate) struct Api {
    show_notification: unsafe extern "C" fn(*const i8),
    block_input: unsafe extern "C" fn(u32),
    draw_rect: unsafe extern "C" fn(f32, f32, f32, f32, u32),
    draw_text: unsafe extern "C" fn(*const i8, f32, f32, f32, u32, i32),
    register: unsafe extern "C" fn(Handle, extern "C" fn()),
    wait: unsafe extern "C" fn(u32),
    keyboard_register: unsafe extern "C" fn(Keyboard),
    game_base: unsafe extern "C" fn() -> Handle,
    game_version: unsafe extern "C" fn() -> u32,
    native_exists: unsafe extern "C" fn(u64) -> i32,

    pub native_init: unsafe extern "C" fn(u64),
    pub native_push: unsafe extern "C" fn(u64),
    pub native_call: unsafe extern "C" fn() -> *mut u64,
}

static API: OnceLock<Api> = OnceLock::new();

fn resolve_api(module: Handle) -> Option<Api> {
    macro_rules! resolve {
        ($name:literal, $ty:ty) => {{
            let p = unsafe {
                GetProcAddress(
                    module,
                    concat!($name, "\0").as_ptr()
                )
            };

            if p == 0 {
                return None;
            }

            unsafe { std::mem::transmute::<usize, $ty>(p) }
        }};
    }

    Some(Api {
        show_notification: resolve!(
            "showNotification",
            unsafe extern "C" fn(*const i8)
        ),
        block_input: resolve!(
            "blockGameInput", unsafe extern "C" fn(u32)
        ),
        draw_rect: resolve!(
            "drawRect", unsafe extern "C" fn(f32, f32, f32, f32, u32)
        ),
        draw_text: resolve!(
            "drawText", unsafe extern "C" fn(*const i8, f32, f32, f32, u32, i32)
        ),
        register: resolve!(
            "scriptRegister",
            unsafe extern "C" fn(Handle, extern "C" fn())
        ),
        wait: resolve!(
            "scriptWait", unsafe extern "C" fn(u32)
        ),
        keyboard_register: resolve!(
            "keyboardHandlerRegister",
            unsafe extern "C" fn(Keyboard)
        ),
        game_base: resolve!(
            "getGameBase", unsafe extern "C" fn() -> Handle
        ),
        game_version: resolve!(
            "getGameVersion", unsafe extern "C" fn() -> u32
        ),
        native_exists: resolve!(
            "nativeExists", unsafe extern "C" fn(u64) -> i32
        ),
        native_init: resolve!(
            "nativeInit", unsafe extern "C" fn(u64)
        ),
        native_push: resolve!(
            "nativePush64", unsafe extern "C" fn(u64)
        ),
        native_call: resolve!(
            "nativeCall", unsafe extern "C" fn() -> *mut u64
        ),
    })
}

#[repr(C)]
struct NativeContext {
    args: *mut u64,
    ret: *mut u64,
    argc: i32,
    retc: i32,
}

type Handler = unsafe extern "C" fn(*mut NativeContext);

static INPUT_ORIGINAL: AtomicUsize = AtomicUsize::new(0);
static FRAME_ORIGINAL: AtomicUsize = AtomicUsize::new(0);

unsafe extern "C" fn input_hook(ctx: *mut NativeContext) {
    if !ctx.is_null() && foreground() {
        let argc = unsafe { (*ctx).argc };
        let args = unsafe { (*ctx).args };

        if argc >= 1
            && !args.is_null()
            && read::<u64>(args as usize)
                .is_some_and(|a| a as u32 == 0xB67162ED)
        {
            if let Some(s) = vm::snapshot() {
                atm::observe(s);
            }
        }
    }

    let original: Handler = unsafe {
        std::mem::transmute(
            INPUT_ORIGINAL.load(Ordering::Acquire)
        )
    };

    unsafe { original(ctx) };
}

unsafe extern "C" fn frame_hook(ctx: *mut NativeContext) {
    if iat::active() && atm::has_pending_write() {
        if let Some(s) = vm::snapshot() {
            atm::apply(s);
        }
    }

    let original: Handler = unsafe {
        std::mem::transmute(
            FRAME_ORIGINAL.load(Ordering::Acquire)
        )
    };

    unsafe { original(ctx) };
}

fn image_size(base: usize) -> Option<usize> {
    if read::<u16>(base)? != 0x5A4D {
        return None;
    }

    let pe = base + read::<u32>(base + 0x3C)? as usize;

    if read::<u32>(pe)? != 0x4550
        || read::<u16>(pe + 24)? != 0x20B
    {
        return None;
    }

    Some(read::<u32>(pe + 24 + 56)? as usize)
}

fn unpatched(address: usize) -> bool {
    let Some(bytes) = read::<[u8; 16]>(address) else {
        return false;
    };

    bytes[0] != 0xE9
        && bytes[0] != 0xEB
        && bytes[0] != 0xCC
        && bytes[..2] != [0xFF, 0x25]
        && !(bytes[0] == 0x48
            && bytes[1] == 0xB8
            && bytes[10] == 0xFF
            && bytes[11] == 0xE0)
}

fn install_hooks(api: &Api) -> bool {
    let build = unsafe { (api.game_version)() };
    let base = unsafe { (api.game_base)() } as usize;

    if build != BUILD || base == 0 {
        log(&format!("Unsupported build {build}"));
        return false;
    }

    let Some(size) = image_size(base) else {
        return false;
    };

    if INPUT_RVA + 16 > size || FRAME_RVA + 16 > size {
        return false;
    }

    if unsafe { (api.native_exists)(0xA1607A446D5B2865) } == 0
        || unsafe { (api.native_exists)(0xEB31C3C7A18DFDD6) } == 0
        || unsafe { (api.native_exists)(0x045C4FA1175DA798) } == 0
    {
        log("Required natives missing");
        return false;
    }

    let input = base + INPUT_RVA;
    let frame = base + FRAME_RVA;

    if !unpatched(input) || !unpatched(frame) {
        log("Native hook conflict; disabled");
        return false;
    }

    vm::init(base, size);

    unsafe {
        if MH_Initialize() != 0 {
            log("MinHook initialization failed");
            return false;
        }

        let mut input_original = std::ptr::null_mut();
        let mut frame_original = std::ptr::null_mut();

        let a = MH_CreateHook(
            input as Handle,
            input_hook as *const () as Handle,
            &mut input_original,
        );

        let b = MH_CreateHook(
            frame as Handle,
            frame_hook as *const () as Handle,
            &mut frame_original,
        );

        if a != 0 || b != 0 {
            log(&format!("MinHook create failed: {a}, {b}"));
            return false;
        }

        INPUT_ORIGINAL.store(
            input_original as usize, Ordering::Release
        );

        FRAME_ORIGINAL.store(
            frame_original as usize, Ordering::Release
        );

        if !iat::install() {
            log("Keyboard initialization failed; disabled");
            return false;
        }

        let a = MH_EnableHook(input as Handle);
        let b = MH_EnableHook(frame as Handle);

        if a != 0 || b != 0 {
            iat::capture(false);

            MH_DisableHook(input as Handle);
            MH_DisableHook(frame as Handle);

            log(&format!("MinHook enable failed: {a}, {b}"));
            return false;
        }

        (api.keyboard_register)(atm::keyboard);
    }

    log("ATM hooks installed");
    true
}

extern "C" fn script_main() {
    let api = API.get().unwrap();

    let active = install_hooks(api);

    log(if active {
        "BetterMoneyTransfer 0.2.2 ready"
    } else {
        "BetterMoneyTransfer inactive"
    });

    if active {
        unsafe {
            (api.show_notification)(
                b"BetterMoneyTransfer 0.2.2 ready\0".as_ptr().cast()
            );
        }
    }

    loop {
        if active {
            ui::tick(api);
            atm::tick(api);
        }

        unsafe { (api.wait)(0) };
    }
}

unsafe extern "system" fn startup(module: Handle) -> u32 {
    log("BetterMoneyTransfer startup");

    let mut pinned = std::ptr::null_mut();

    // PIN | FROM_ADDRESS: hooks remain valid until process exit.
    if unsafe {
        GetModuleHandleExW(
            5,
            startup as *const () as *const u16,
            &mut pinned,
        )
    } == 0 {
        log("Could not pin plugin; disabled");
        return 0;
    }

    let name: Vec<u16> =
        "ViceHook.dll".encode_utf16().chain(Some(0)).collect();

    for _ in 0..600 {
        let mut vh = std::ptr::null_mut();

        if unsafe {
            GetModuleHandleExW(1, name.as_ptr(), &mut vh)
        } != 0 {
            let Some(api) = resolve_api(vh) else {
                log("ViceHook SDK exports missing");
                return 0;
            };

            if API.set(api).is_err() {
                return 0;
            }

            unsafe {
                (API.get().unwrap().register)(module, script_main)
            };

            log("Script fiber registered");
            return 0;
        }

        unsafe { Sleep(100) };
    }

    log("ViceHook not found; disabled");
    0
}

#[unsafe(no_mangle)]
pub extern "system" fn DllMain(
    module: Handle,
    reason: u32,
    _reserved: Handle,
) -> i32 {
    if reason == 1 {
        unsafe {
            let thread = CreateThread(
                std::ptr::null_mut(),
                0,
                startup,
                module,
                0,
                std::ptr::null_mut(),
            );

            if !thread.is_null() {
                CloseHandle(thread);
            }
        }
    }

    1
}