use std::arch::asm;
use std::sync::atomic::{AtomicI32, AtomicUsize, Ordering};

use crate::read;

static SLOT: AtomicI32 = AtomicI32::new(-1);
static BASE: AtomicUsize = AtomicUsize::new(0);
static END: AtomicUsize = AtomicUsize::new(0);

pub fn init(base: usize, size: usize) {
    BASE.store(base, Ordering::Release);
    END.store(base + size, Ordering::Release);
}

fn in_game(p: usize) -> bool {
    p >= BASE.load(Ordering::Acquire)
        && p < END.load(Ordering::Acquire)
}

#[derive(Clone, Copy)]
pub struct Snapshot {
    pub vm: usize,
    pub controller: usize,
    pub pc: usize,
    pub menu: u32,
    pub focus: u32,
    pub amount: u32,
    pub displayed: u32,
    pub maximum: u32,
    pub direction: u32,
    pub last_repeat: u32,
}

fn thread_at(tls: usize, slot: usize) -> Option<usize> {
    let block = read::<usize>(tls + slot * 8)?;
    let vm = read::<usize>(block.checked_add(0x1478)?)?;
    let vt = read::<usize>(vm)?;

    if !in_game(vt) {
        return None;
    }

    let f4 = read::<usize>(vt + 0x20)?;

    if !in_game(f4) {
        return None;
    }

    Some(vm)
}

fn current_vm() -> Option<usize> {
    let tls: usize;

    unsafe {
        asm!(
            "mov {}, gs:[0x58]",
            out(reg) tls,
            options(nostack, readonly, preserves_flags)
        );
    }

    if tls == 0 {
        return None;
    }

    let cached = SLOT.load(Ordering::Relaxed);

    if cached >= 0 {
        return thread_at(tls, cached as usize);
    }

    for slot in 0..128 {
        if let Some(vm) = thread_at(tls, slot) {
            SLOT.store(slot as i32, Ordering::Relaxed);
            crate::log(&format!("TLS slot={slot}"));
            return Some(vm);
        }
    }

    None
}

pub fn snapshot() -> Option<Snapshot> {
    let vm = current_vm()?;
    let t = read::<[u64; 20]>(vm)?;

    let base = t[8] as usize;
    let frame = t[9] as usize;
    let end = t[11] as usize;
    let stack_base = t[16] as usize;
    let stack_end = t[17] as usize;

    if base == 0
        || frame < base
        || frame >= end
        || end - frame < 56
        || (frame - base) % 56 != 0
        || stack_base == 0
        || stack_end <= stack_base
    {
        return None;
    }

    let f = read::<[u64; 7]>(frame)?;
    let program = f[1] as usize;
    let args = f[2] as usize;

    if program == 0
        || f[3] == 0
        || args < stack_base
        || args >= stack_end
        || stack_end - args < 8
    {
        return None;
    }

    if read::<u32>(program + 0x10)? != 0x17CA1D94
        || read::<u16>(program + 0x18)? != 111
    {
        return None;
    }

    let code = read::<usize>(program + 0xE8)?;

    if code == 0 {
        return None;
    }

    let pc = (f[0] as usize).checked_sub(code)?;

    if !(0x1E99B6..0x1E9BCA).contains(&pc) {
        return None;
    }

    let controller = read::<usize>(args)?;
    let c = read::<[u64; 17]>(controller)?;

    if (c[1] >> 32) as u32 != 0x81B00DFB
        || c[16] & 0xFF != 1
    {
        return None;
    }

    let delegate = c[8] as usize;
    let model = c[9] as usize;

    let d = read::<[u64; 6]>(delegate)?;
    let m = read::<[u64; 8]>(model)?;

    if d[3] != 0x1E9E53 || d[5] as usize != controller {
        return None;
    }

    let cash = c[10] as u32;
    let cash_room = (c[10] >> 32) as u32;
    let bank = c[11] as u32;
    let bank_room = (c[11] >> 32) as u32;

    let menu = (c[12] >> 32) as u32;

    if menu != 2 && menu != 4 {
        return None;
    }

    let (displayed, maximum) = if menu == 4 {
        (m[6] as u32, bank.min(cash_room))
    } else {
        (m[7] as u32, cash.min(bank_room))
    };

    Some(Snapshot {
        vm,
        controller,
        pc,
        menu,
        focus: ((c[16] >> 8) & 0xFF) as u32,
        amount: c[13] as u32,
        displayed,
        maximum,
        direction: c[15] as u32,
        last_repeat: (c[14] >> 32) as u32,
    })
}