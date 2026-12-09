use std::ffi::c_void;
use std::sync::atomic::{
    AtomicU64, AtomicUsize, Ordering
};

use crate::{foreground, now, read, GetModuleHandleW};

#[link(name = "kernel32")]
unsafe extern "system" {
    fn VirtualProtect(
        address: *mut c_void,
        size: usize,
        protection: u32,
        old: *mut u32,
    ) -> i32;
}

static PREVIOUS: AtomicUsize = AtomicUsize::new(0);
static CAPTURE_UNTIL: AtomicU64 = AtomicU64::new(0);

pub fn managed(vk: i32) -> bool {
    (0x30..=0x39).contains(&vk)
        || (0x60..=0x69).contains(&vk)
        || matches!(vk, 0x08 | 0x2E | 0x24 | 0x23)
}

pub fn capture(active: bool) {
    CAPTURE_UNTIL.store(
        if active { now() + 200 } else { 0 },
        Ordering::Release,
    );
}

pub fn active() -> bool {
    now() < CAPTURE_UNTIL.load(Ordering::Acquire)
        && foreground()
}

type KeyFn = unsafe extern "system" fn(i32) -> i16;

unsafe extern "system" fn key_state(vk: i32) -> i16 {
    let previous = PREVIOUS.load(Ordering::Acquire);

    if previous == 0 {
        return 0;
    }

    let original: KeyFn =
        unsafe { std::mem::transmute(previous) };

    let state = unsafe { original(vk) };

    if managed(vk) && active() {
        0
    } else {
        state
    }
}

fn name_matches(
    address: usize,
    expected: &[u8],
    ignore_case: bool,
) -> bool {
    for (i, &expected_byte) in expected.iter().enumerate() {
        let Some(actual) = read::<u8>(address + i) else {
            return false;
        };

        if ignore_case {
            if !actual.eq_ignore_ascii_case(&expected_byte) {
                return false;
            }
        } else if actual != expected_byte {
            return false;
        }
    }

    read::<u8>(address + expected.len()) == Some(0)
}

fn find_slot(base: usize) -> Option<usize> {
    if read::<u16>(base)? != 0x5A4D {
        return None;
    }

    let pe = base + read::<u32>(base + 0x3C)? as usize;

    if read::<u32>(pe)? != 0x4550
        || read::<u16>(pe + 24)? != 0x20B
    {
        return None;
    }

    let size = read::<u32>(pe + 24 + 56)? as usize;
    let import = read::<u32>(pe + 24 + 120)? as usize;
    let import_size = read::<u32>(pe + 24 + 124)? as usize;

    if import == 0 || import >= size {
        return None;
    }

    for i in 0..(import_size / 20).min(4096) {
        let desc = base + import + i * 20;
        let d = read::<[u32; 5]>(desc)?;

        if d[3] == 0 {
            break;
        }

        if d[3] as usize >= size {
            return None;
        }

        if !name_matches(
            base + d[3] as usize,
            b"user32.dll",
            true,
        ) {
            continue;
        }

        let names = d[0] as usize;
        let iat = d[4] as usize;

        if names == 0 || iat == 0 {
            return None;
        }

        for j in 0..16384 {
            let n = names + j * 8;
            let s = iat + j * 8;

            if n + 8 > size || s + 8 > size {
                return None;
            }

            let entry = read::<u64>(base + n)?;

            if entry == 0 {
                break;
            }

            if entry >> 63 != 0
                || entry >= size as u64
            {
                continue;
            }

            if name_matches(
                base + entry as usize + 2,
                b"GetAsyncKeyState",
                false,
            ) {
                return Some(base + s);
            }
        }
    }

    None
}

pub fn install() -> bool {
    let base = unsafe {
        GetModuleHandleW(std::ptr::null())
    } as usize;

    let Some(slot) = find_slot(base) else {
        crate::log("GetAsyncKeyState IAT slot not found");
        return false;
    };

    let Some(previous) = read::<usize>(slot) else {
        return false;
    };

    let hook = key_state as *const () as usize;

    if previous == 0 || previous == hook || slot % 8 != 0 {
        return false;
    }

    let mut old = 0u32;

    unsafe {
        if VirtualProtect(
            slot as *mut c_void, 8, 0x04, &mut old
        ) == 0 {
            return false;
        }

        PREVIOUS.store(previous, Ordering::Release);

        let atomic = &*(slot as *const AtomicUsize);

        let result = atomic.compare_exchange(
            previous,
            hook,
            Ordering::AcqRel,
            Ordering::Acquire,
        );

        let mut ignored = 0;

        if VirtualProtect(
            slot as *mut c_void, 8, old, &mut ignored
        ) == 0 {
            crate::log("Warning: IAT protection restore failed");
        }

        if result.is_err() {
            crate::log("IAT changed during installation");
            return false;
        }
    }

    crate::log(&format!(
        "Keyboard IAT installed: previous=0x{previous:X}"
    ));

    true
}