use std::ffi::CString;
use std::sync::Mutex;

use crate::{atm, foreground, now, Api};

const A: u32 = 0xC3;
const B: u32 = 0xC4;
const Y: u32 = 0xC6;

const UP: u32 = 0xCB;
const DOWN: u32 = 0xCC;
const LEFT: u32 = 0xCD;
const RIGHT: u32 = 0xCE;

const LABELS: [&str; 15] = [
    "1", "2", "3",
    "4", "5", "6",
    "7", "8", "9",
    "MIN", "0", "MAX",
    "DEL", "RESET", "OK",
];

const KEYS: [u32; 14] = [
    0x31, 0x32, 0x33,
    0x34, 0x35, 0x36,
    0x37, 0x38, 0x39,
    0x24, 0x30, 0x23,
    0x08, 0x2E,
];

struct Ui {
    open: bool,
    selected: usize,
    held: u32,
    closed_at: u64,
    close_on_a_release: bool,
}

static UI: Mutex<Ui> = Mutex::new(Ui {
    open: false,
    selected: 0,
    held: 0,
    closed_at: 0,
    close_on_a_release: false,
});

fn nav_bit(key: u32) -> u32 {
    match key {
        A => 1,
        B => 2,
        UP => 4,
        DOWN => 8,
        LEFT => 16,
        RIGHT => 32,
        _ => 0,
    }
}

fn close(ui: &mut Ui) {
    if ui.open {
        ui.open = false;
        ui.close_on_a_release = false;
        ui.closed_at = now();
        crate::log("Controller keypad closed");
    }
}

pub fn keyboard(key: u32, was_down: bool, is_up: bool) -> bool {
    let bit = nav_bit(key);

    if bit == 0 && key != Y {
        return false;
    }

    let available = atm::view().is_some();
    let mut action = None;

    {
        let mut ui = UI.lock().unwrap();

        if is_up {
            ui.held &= !bit;

            if key == A && ui.close_on_a_release {
                close(&mut ui);
            }

            return true;
        }

        ui.held |= bit;

        if was_down {
            return true;
        }

        if !available {
            close(&mut ui);
            return true;
        }

        if ui.close_on_a_release {
            return true;
        }

        if !ui.open {
            if key == Y {
                ui.open = true;
                ui.selected = 0;
                ui.closed_at = 0;
                crate::log("Controller keypad opened");
            }

            return true;
        }

        match key {
            UP => {
                ui.selected = (ui.selected + 12) % 15;
            }
            DOWN => {
                ui.selected = (ui.selected + 3) % 15;
            }
            LEFT => {
                let row = ui.selected / 3;
                let col = ui.selected % 3;
                ui.selected = row * 3 + (col + 2) % 3;
            }
            RIGHT => {
                let row = ui.selected / 3;
                let col = ui.selected % 3;
                ui.selected = row * 3 + (col + 1) % 3;
            }
            A => {
                if ui.selected == 14 {
                    ui.close_on_a_release = true;
                } else {
                    action = Some(KEYS[ui.selected]);
                }
            }
            B | Y => close(&mut ui),
            _ => {}
        }
    }

    if let Some(key) = action {
        atm::edit_key(key);
    }

    true
}

fn rect(api: &Api, x: f32, y: f32, w: f32, h: f32, color: u32) {
    unsafe {
        (api.draw_rect)(x, y, w, h, color);
    }
}

fn text(api: &Api, value: &str, x: f32, y: f32, size: f32, color: u32) {
    if let Ok(value) = CString::new(value) {
        unsafe {
            (api.draw_text)(value.as_ptr(), x, y, size, color, 1);
        }
    }
}

pub fn tick(api: &Api) {
    let view = atm::view();

    let (open, selected, block) = {
        let mut ui = UI.lock().unwrap();

        if !foreground() {
            close(&mut ui);
            ui.held = 0;
            ui.closed_at = 0;
            return;
        }

        if view.is_none() {
            close(&mut ui);
        }

        let elapsed = now().saturating_sub(ui.closed_at);

        // Prevent the closing A/B press from reaching the ATM.
        // Never keep blocking indefinitely if a release is missed.
        let drain = ui.closed_at != 0
            && (elapsed < 150 || (ui.held != 0 && elapsed < 1000));

        (ui.open, ui.selected, ui.open || drain)
    };

    if block {
        unsafe {
            (api.block_input)(2);
        }
    }

    let Some((amount, maximum)) = view else {
        return;
    };

    if !open {
        return;
    }

    // Right-hand panel, leaving the original ATM visible.
    let x = 0.735;
    let y = 0.20;
    let w = 0.245;
    let h = 0.56;

    rect(api, x, y, w, h, 0x23182FF2);
    rect(api, x, y, w, 0.005, 0xB99AEFFF);

    text(api, "BetterMoneyTransfer",
        x + w / 2.0, y + 0.018, 0.025, 0xFFFFFFFF);

    text(api, &format!("${amount}"),
        x + w / 2.0, y + 0.063, 0.048, 0xE2CCFFFF);

    text(api, &format!("MAX: ${maximum}"),
        x + w / 2.0, y + 0.119, 0.020, 0xC0B0CCFF);

    let gap = 0.006;
    let bw = (w - 0.024 - gap * 2.0) / 3.0;
    let bh = 0.063;

    for (i, label) in LABELS.iter().enumerate() {
        let bx = x + 0.012 + (i % 3) as f32 * (bw + gap);
        let by = y + 0.160 + (i / 3) as f32 * (bh + gap);

        let color = if i == selected {
            0x9463C9FF
        } else {
            0x483455FF
        };

        rect(api, bx, by, bw, bh, color);

        if i == selected {
            rect(api, bx, by, bw, 0.004, 0xFFFFFFFF);
        }

        text(api, label,
            bx + bw / 2.0,
            by + 0.016,
            0.026,
            0xFFFFFFFF);
    }

    text(api, "D-Pad | A: Select | B: Close",
        x + w / 2.0, y + 0.520, 0.017, 0xD5C5E2FF);
}