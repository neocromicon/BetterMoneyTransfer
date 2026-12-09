use std::sync::Mutex;

use crate::{foreground, now, log, write, Api, arrows_down};
use crate::{iat, vm::Snapshot};

struct Edit {
    vm: usize,
    menu: u32,
    last_seen: u64,
    amount: u32,
    maximum: u32,
    direction: u32,
    digits: String,
    editing: bool,
    queued: Option<u32>,
    armed: Option<u64>,
    verify: Option<u32>,
}

static STATE: Mutex<Option<Edit>> = Mutex::new(None);

fn clamp(value: u32, maximum: u32) -> u32 {
    value.clamp(10.min(maximum), maximum)
}

fn valid(s: &Snapshot) -> bool {
    foreground()
        && s.focus == 1
        && s.amount == s.displayed
        && s.maximum <= i32::MAX as u32
}

pub fn observe(s: Snapshot) {
    let mut guard = STATE.lock().unwrap();
    let time = now();

    if !valid(&s) {
        *guard = None;
        iat::capture(false);
        return;
    }

    iat::capture(true);

    let fresh = guard.as_ref().is_none_or(|a| {
        a.vm != s.vm
            || a.menu != s.menu
            || time.saturating_sub(a.last_seen) > 200
    });

    if fresh {
        *guard = Some(Edit {
            vm: s.vm,
            menu: s.menu,
            last_seen: time,
            amount: s.amount,
            maximum: s.maximum,
            direction: s.direction,
            digits: String::new(),
            editing: false,
            queued: None,
            armed: None,
            verify: None,
        });

        log(&format!(
            "ATM active menu={} amount={} max={}",
            s.menu, s.amount, s.maximum
        ));

        return;
    }

    let a = guard.as_mut().unwrap();

    if let Some(expected) = a.verify.take() {
        if s.amount == expected {
            log(&format!("UI synchronized: {}", s.amount));
        } else {
            log("UI synchronization failed");
            a.editing = false;
            a.digits.clear();
            a.queued = None;
        }
    }

    if s.amount != a.amount || arrows_down() {
        a.editing = false;
        a.digits.clear();
        a.queued = None;
        a.armed = None;
    }

    if a.armed.is_some_and(|sent| {
        time.saturating_sub(sent) > 300
    }) {
        a.armed = None;
        a.queued = None;
        a.editing = false;
        log("Input pulse timeout");
    }

    a.amount = s.amount;
    a.maximum = s.maximum;
    a.direction = s.direction;
    a.last_seen = time;
}

pub extern "C" fn keyboard(
    key: u32,
    _repeats: u16,
    _scan: u8,
    _extended: i32,
    alt: i32,
    was_down: i32,
    is_up: i32,
) {
    if crate::ui::keyboard(key, was_down != 0, is_up != 0) {
        return;
    }

    if is_up != 0 || was_down != 0 || alt != 0
        || !iat::managed(key as i32)
    {
        return;
    }

    edit_key(key);
}

pub fn view() -> Option<(u32, u32)> {
    if !iat::active() {
        return None;
    }

    let guard = STATE.lock().unwrap();
    let a = guard.as_ref()?;

    if now().saturating_sub(a.last_seen) > 200 {
        return None;
    }

    Some((a.amount, a.maximum))
}

pub fn edit_key(key: u32) {
    if !iat::active() {
        return;
    }

    let mut guard = STATE.lock().unwrap();
    let Some(a) = guard.as_mut() else { return; };

    if now().saturating_sub(a.last_seen) > 200 {
        return;
    }

    let digit = match key {
        0x30..=0x39 => Some(key - 0x30),
        0x60..=0x69 => Some(key - 0x60),
        _ => None,
    };

    if let Some(digit) = digit {
        if !a.editing {
            a.digits.clear();
        }

        a.editing = true;

        if a.digits.len() < 8 {
            a.digits.push((b'0' + digit as u8) as char);
        }
    } else {
        match key {
            0x08 => {
                if !a.editing {
                    a.digits = a.amount.to_string();
                }

                a.editing = true;
                a.digits.pop();
            }
            0x2E => {
                a.digits.clear();
                a.editing = false;
            }
            0x24 => {
                a.digits = 10.min(a.maximum).to_string();
                a.editing = false;
            }
            0x23 => {
                a.digits = a.maximum.to_string();
                a.editing = false;
            }
            _ => return,
        }
    }

    let value = a.digits.parse::<u32>().unwrap_or(0);
    let target = clamp(value, a.maximum);

    a.queued = if a.maximum != 0
        && (target != a.amount || a.armed.is_some())
    {
        Some(target)
    } else {
        None
    };

    log(&format!(
        "digits={} target={} max={}",
        a.digits, target, a.maximum
    ));
}

pub fn has_pending_write() -> bool {
    STATE.lock()
        .map(|guard| {
            guard.as_ref().is_some_and(|a| {
                a.armed.is_some() && a.queued.is_some()
            })
        })
        .unwrap_or(false)
}

pub fn apply(s: Snapshot) {
    if !valid(&s) || s.pc != 0x1E9B03
        || s.direction != 1 || s.last_repeat != 0
        || arrows_down()
    {
        return;
    }

    let mut guard = STATE.lock().unwrap();
    let Some(a) = guard.as_mut() else { return; };
    let Some(sent) = a.armed else { return; };
    let Some(target) = a.queued else { return; };

    if a.vm != s.vm
        || a.menu != s.menu
        || a.amount != s.amount
        || now().saturating_sub(sent) > 300
        || !iat::active()
    {
        return;
    }

    a.armed = None;
    a.queued = None;

    if s.maximum == 0 || target != clamp(target, s.maximum) {
        return;
    }

    let seed = target - 1;

    if write(s.controller + 0x68, seed) {
        a.amount = target;
        a.verify = Some(target);

        log(&format!(
            "applied menu={} target={target}",
            s.menu
        ));
    } else {
        a.editing = false;
        log("Controller write failed");
    }
}

pub fn tick(api: &Api) {
    {
        let mut guard = STATE.lock().unwrap();

        let stale = guard.as_ref().is_none_or(|a| {
            !foreground()
                || now().saturating_sub(a.last_seen) > 200
        });

        if stale {
            *guard = None;
            iat::capture(false);
            return;
        }

        let a = guard.as_mut().unwrap();

        if a.queued.is_none()
            || a.armed.is_some()
            || a.direction != 0
            || arrows_down()
        {
            return;
        }

        a.armed = Some(now());
    }

    let ok = unsafe {
        (api.native_init)(0x045C4FA1175DA798);
        (api.native_push)(0);
        (api.native_push)(0x5909B64B);
        (api.native_push)(0x3F800000);

        let result = (api.native_call)();

        !result.is_null() && *result != 0
    };

    if !ok {
        if let Some(a) = STATE.lock().unwrap().as_mut() {
            a.armed = None;
            a.queued = None;
        }

        log("Virtual input failed");
    }
}