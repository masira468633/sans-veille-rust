//! Sans Veille — empêche l'écran et le PC de se mettre en veille.
//! UI Win32 native dessinée en GDI, zéro crate externe, RAM minimale.
#![windows_subsystem = "windows"]

mod win;

use core::ffi::c_void;
use core::mem::{size_of, transmute, zeroed};
use core::ptr::{null, null_mut};
use win::*;

// ---------- Constantes d'interface ----------
const CLASS_NAME: &str = "SansVeilleWindowClass";
const WINDOW_TITLE: &str = "Sans Veille";
const CLIENT_H: i32 = 394;
/// Largeur logique minimale de la fenêtre (le contenu reste lisible en dessous
/// de l'ancienne largeur initiale 440 : carte étirée, commandes ancrées à droite).
/// C'est aussi la largeur au lancement.
const MIN_W: i32 = 300;
const WINDOW_STYLE: DWORD =
    WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX | WS_THICKFRAME;
const TIMER_ID: usize = 1;
const ICON_RESOURCE_ID: usize = 1;

const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

const C_BG: COLORREF = rgb(14, 17, 22);
const C_CARD: COLORREF = rgb(19, 24, 33);
const C_TEXT: COLORREF = rgb(248, 250, 252);
const C_TEXT_SOFT: COLORREF = rgb(229, 231, 235);
const C_WHITE: COLORREF = rgb(255, 255, 255);
const C_MUTED: COLORREF = rgb(156, 163, 175);
const C_DIM: COLORREF = rgb(107, 114, 128);
const C_FAINT: COLORREF = rgb(90, 100, 114);
const C_TIMER_OFF: COLORREF = rgb(51, 60, 74);
const C_GREEN: COLORREF = rgb(52, 211, 153);
const C_GREEN_RING: COLORREF = rgb(10, 58, 46);
const C_GRAY: COLORREF = rgb(107, 114, 128);
const C_GRAY_RING: COLORREF = rgb(31, 41, 55);
const C_BLUE: COLORREF = rgb(37, 99, 235);
const C_BLUE_HOVER: COLORREF = rgb(59, 130, 246);
const C_BLUE_PRESS: COLORREF = rgb(29, 78, 216);
const C_DARK_BTN: COLORREF = rgb(31, 38, 51);
const C_DARK_HOVER: COLORREF = rgb(59, 29, 34);
const C_DARK_PRESS: COLORREF = rgb(42, 20, 24);
const C_RED: COLORREF = rgb(252, 165, 165);
const C_SW_ON: COLORREF = rgb(52, 211, 153);
const C_SW_ON_HOVER: COLORREF = rgb(110, 231, 183);
const C_SW_OFF: COLORREF = rgb(51, 61, 78);
const C_SW_OFF_HOVER: COLORREF = rgb(71, 85, 105);
const C_KNOB_ON: COLORREF = rgb(255, 255, 255);
const C_KNOB_OFF: COLORREF = rgb(203, 213, 225);
const C_STEP: COLORREF = rgb(28, 36, 48);
const C_STEP_HOVER: COLORREF = rgb(42, 52, 68);

// Cibles interactives (survol / clic)
const H_NONE: u8 = 0;
const H_MAIN: u8 = 1;
const H_SWITCH: u8 = 2;
const H_MINUS: u8 = 3;
const H_PLUS: u8 = 4;

// Indices des polices dans AppState::fonts
const FONT_COUNT: usize = 7;
const F_STATUS: usize = 0;
const F_SUB: usize = 1;
const F_BIG: usize = 2;
const F_CAP: usize = 3;
const F_BTN: usize = 4;
const F_HINT: usize = 5;
const F_VALUE: usize = 6;
const FONT_PX: [i32; FONT_COUNT] = [12, 13, 44, 11, 15, 11, 13];
const FONT_WEIGHT: [i32; FONT_COUNT] = [600, 400, 600, 400, 600, 400, 600];

/// Durées proposées par le minuteur (minutes) ; 0 = illimité.
const TIMER_VALUES: [u32; 33] = [
    0, 5, 10, 15, 20, 25, 30, 35, 40, 45, 50, 55, 60, 75, 90, 105, 120, 135, 150, 165, 180, 210,
    240, 270, 300, 330, 360, 420, 480, 540, 600, 660, 720,
];

/// "Segoe UI" en UTF-16, terminé par NUL.
const FACE: [u16; 9] = [0x53, 0x65, 0x67, 0x6F, 0x65, 0x20, 0x55, 0x49, 0];

struct AppState {
    active: bool,
    keep_screen: bool,
    timer_min: u32,
    stopped_by_timer: bool,
    started: u64,
    deadline: u64,
    hover: u8,
    pressed: bool,
    dpi: u32,
    client_w: i32,
    client_h: i32,
    maximized: bool,
    card: RECT,
    btn: RECT,
    sw: RECT,
    minus: RECT,
    plus: RECT,
    fonts: [HFONT; FONT_COUNT],
}

impl AppState {
    fn new() -> Self {
        Self {
            active: false,
            keep_screen: true,
            timer_min: 0,
            stopped_by_timer: false,
            started: 0,
            deadline: 0,
            hover: H_NONE,
            pressed: false,
            dpi: 96,
            client_w: MIN_W,
            client_h: CLIENT_H,
            maximized: false,
            card: RECT::default(),
            btn: RECT::default(),
            sw: RECT::default(),
            minus: RECT::default(),
            plus: RECT::default(),
            fonts: [null_mut(); FONT_COUNT],
        }
    }
}

// ---------- Utilitaires ----------
fn to_wide_nul(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(core::iter::once(0)).collect()
}

fn format_elapsed(total: u64) -> String {
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    format!("{h:02}:{m:02}:{s:02}")
}

fn timer_label(min: u32) -> String {
    match min {
        0 => "Illimité".to_string(),
        m if m < 60 => format!("{m} min"),
        m => {
            let h = m / 60;
            let r = m % 60;
            if r == 0 {
                format!("{h} h")
            } else {
                format!("{h} h {r:02}")
            }
        }
    }
}

fn step_timer_index(cur: u32, dir: i32) -> u32 {
    let idx = TIMER_VALUES.iter().position(|&v| v == cur).unwrap_or(0) as i32;
    let next = (idx + dir).clamp(0, TIMER_VALUES.len() as i32 - 1);
    TIMER_VALUES[next as usize]
}

fn hit_target(s: &AppState, x: i32, y: i32) -> u8 {
    let inside = |r: &RECT| x >= r.left && x < r.right && y >= r.top && y < r.bottom;
    if inside(&s.btn) {
        H_MAIN
    } else if inside(&s.sw) {
        H_SWITCH
    } else if inside(&s.minus) {
        H_MINUS
    } else if inside(&s.plus) {
        H_PLUS
    } else {
        H_NONE
    }
}

unsafe fn state_ptr(hwnd: HWND) -> *mut AppState {
    GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut AppState
}

unsafe fn state_mut(hwnd: HWND) -> &'static mut AppState {
    &mut *(state_ptr(hwnd))
}

unsafe fn load_func(lib_name: &str, proc_name: &[u8]) -> *const c_void {
    let lib = GetModuleHandleW(to_wide_nul(lib_name).as_ptr());
    if lib.is_null() {
        return null();
    }
    GetProcAddress(lib, proc_name.as_ptr())
}

unsafe fn setup_dpi_awareness() {
    let f = load_func("user32.dll", b"SetProcessDpiAwarenessContext\0");
    if !f.is_null() {
        let set: unsafe extern "system" fn(*mut c_void) -> BOOL = transmute(f);
        set(-4isize as *mut c_void); // PER_MONITOR_AWARE_V2
    } else {
        SetProcessDPIAware();
    }
}

unsafe fn get_system_dpi() -> u32 {
    let f = load_func("user32.dll", b"GetDpiForSystem\0");
    if !f.is_null() {
        let get: unsafe extern "system" fn() -> u32 = transmute(f);
        let d = get();
        if d != 0 {
            return d;
        }
    }
    96
}

unsafe fn get_dpi(hwnd: HWND) -> u32 {
    let f = load_func("user32.dll", b"GetDpiForWindow\0");
    if !f.is_null() {
        let get: unsafe extern "system" fn(HWND) -> u32 = transmute(f);
        let d = get(hwnd);
        if d != 0 {
            return d;
        }
    }
    96
}

unsafe fn apply_dwm(hwnd: HWND, round: bool) {
    let lib = LoadLibraryW(to_wide_nul("dwmapi.dll").as_ptr());
    if lib.is_null() {
        return;
    }
    let f = GetProcAddress(lib, b"DwmSetWindowAttribute\0".as_ptr());
    if f.is_null() {
        FreeLibrary(lib);
        return;
    }
    let dwm: unsafe extern "system" fn(HWND, u32, *const c_void, u32) -> i32 = transmute(f);
    let dark: BOOL = 1;
    dwm(hwnd, 20, &dark as *const BOOL as *const c_void, 4);
    // Une fenêtre maximisée ne doit pas avoir de coins arrondis (sinon on voit le fond).
    let pref: u32 = if round { 2 } else { 1 }; // DWMWCP_ROUND / DWMWCP_DONOTROUND
    dwm(hwnd, 33, &pref as *const u32 as *const c_void, 4);
    FreeLibrary(lib);
}

unsafe fn recompute_layout(s: &mut AppState) {
    let sc = s.dpi as f32 / 96.0;
    let px = |v: f32| -> i32 { (v * sc).round() as i32 };
    // La fenêtre ne peut pas être plus petite que la taille de base (min track
    // size imposé via WM_GETMINMAXINFO), mais on borne quand même par sécurité.
    let w = s.client_w.max(px(MIN_W as f32));
    let h = s.client_h.max(px(CLIENT_H as f32));
    // En hauteur, le bloc de contenu (394 px logiques) est centré verticalement.
    let yoff = (h - px(CLIENT_H as f32)) / 2;
    let top = |v: f32| -> i32 { yoff + px(v) };

    s.btn = RECT {
        left: w / 2 - px(112.0),
        top: top(288.0),
        right: w / 2 + px(112.0),
        bottom: top(338.0),
    };

    // La carte s'étire en largeur, ses deux lignes sont ancrées à droite.
    s.card = RECT {
        left: px(16.0),
        top: top(174.0),
        right: w - px(16.0),
        bottom: top(268.0),
    };

    // Ligne 1 : interrupteur.
    s.sw = RECT {
        left: w - px(90.0),
        top: top(186.0),
        right: w - px(36.0),
        bottom: top(214.0),
    };
    // Ligne 2 : − valeur + (marge droite de 32, valeur 108 px logiques).
    s.minus = RECT {
        left: w - px(196.0),
        top: top(226.0),
        right: w - px(168.0),
        bottom: top(254.0),
    };
    s.plus = RECT {
        left: w - px(60.0),
        top: top(226.0),
        right: w - px(32.0),
        bottom: top(254.0),
    };
}

unsafe fn build_fonts(s: &mut AppState) {
    for f in s.fonts.iter_mut() {
        if !f.is_null() {
            DeleteObject(*f);
        }
        *f = null_mut();
    }
    for i in 0..FONT_COUNT {
        let h = -MulDiv(FONT_PX[i], s.dpi as i32, 96);
        s.fonts[i] = CreateFontW(
            h,
            0,
            0,
            0,
            FONT_WEIGHT[i],
            0,
            0,
            0,
            1, // DEFAULT_CHARSET
            0,
            0,
            5, // CLEARTYPE_QUALITY
            0,
            FACE.as_ptr(),
        );
    }
}

// ---------- Dessin ----------
unsafe fn draw_text(hdc: HDC, text: &str, r: RECT, font: HFONT, color: COLORREF, align: UINT) {
    let wide: Vec<u16> = text.encode_utf16().collect();
    let mut rc = r;
    SelectObject(hdc, font);
    SetTextColor(hdc, color);
    SetBkMode(hdc, TRANSPARENT);
    DrawTextW(
        hdc,
        wide.as_ptr(),
        wide.len() as i32,
        &mut rc,
        align | DT_SINGLELINE | DT_NOPREFIX,
    );
}

unsafe fn fill_ellipse(hdc: HDC, l: i32, t: i32, r: i32, b: i32, color: COLORREF) {
    let old_pen = SelectObject(hdc, GetStockObject(NULL_PEN));
    let br = CreateSolidBrush(color);
    let old_br = SelectObject(hdc, br);
    Ellipse(hdc, l, t, r, b);
    SelectObject(hdc, old_br);
    SelectObject(hdc, old_pen);
    DeleteObject(br);
}

unsafe fn fill_round_rect(hdc: HDC, l: i32, t: i32, r: i32, b: i32, radius: i32, color: COLORREF) {
    let old_pen = SelectObject(hdc, GetStockObject(NULL_PEN));
    let br = CreateSolidBrush(color);
    let old_br = SelectObject(hdc, br);
    RoundRect(hdc, l, t, r, b, radius * 2, radius * 2);
    SelectObject(hdc, old_br);
    SelectObject(hdc, old_pen);
    DeleteObject(br);
}

unsafe fn paint(hwnd: HWND) {
    let mut ps: PAINTSTRUCT = zeroed();
    let hdc = BeginPaint(hwnd, &mut ps);
    let mut client = RECT::default();
    GetClientRect(hwnd, &mut client);
    let w = client.right.max(1);
    let h = client.bottom.max(1);

    let mem = CreateCompatibleDC(hdc);
    let bmp = CreateCompatibleBitmap(hdc, w, h);
    let old_bmp = SelectObject(mem, bmp);

    let ptr = state_ptr(hwnd);
    if !ptr.is_null() {
        let s = &*ptr;
        let sc = s.dpi as f32 / 96.0;
        let px = |v: f32| -> i32 { (v * sc).round() as i32 };
        // Même décalage vertical que recompute_layout : bloc centré en hauteur.
        let yoff = (h - px(CLIENT_H as f32)).max(0) / 2;
        let vt = |v: f32| -> i32 { yoff + px(v) };

        // Fond
        let bg = CreateSolidBrush(C_BG);
        let full = RECT {
            left: 0,
            top: 0,
            right: w,
            bottom: h,
        };
        FillRect(mem, &full, bg);
        DeleteObject(bg);

        let now = GetTickCount64();

        // Ligne d'état : pastille + ACTIF/INACTIF + portée courante
        let (dot, ring, status_txt, status_col) = if s.active {
            (C_GREEN, C_GREEN_RING, "ACTIF", C_GREEN)
        } else {
            (C_GRAY, C_GRAY_RING, "INACTIF", C_MUTED)
        };
        let cx = px(34.0);
        let cy = vt(34.0);
        fill_ellipse(
            mem,
            cx - px(8.0),
            cy - px(8.0),
            cx + px(8.0),
            cy + px(8.0),
            ring,
        );
        fill_ellipse(
            mem,
            cx - px(4.5),
            cy - px(4.5),
            cx + px(4.5),
            cy + px(4.5),
            dot,
        );

        draw_text(
            mem,
            status_txt,
            RECT {
                left: px(50.0),
                top: vt(24.0),
                right: px(240.0),
                bottom: vt(44.0),
            },
            s.fonts[F_STATUS],
            status_col,
            DT_LEFT | DT_VCENTER,
        );
        let scope_txt = if s.keep_screen {
            "Écran + veille système"
        } else {
            "Veille système seule"
        };
        draw_text(
            mem,
            scope_txt,
            RECT {
                left: px(140.0),
                top: vt(24.0),
                right: w - px(28.0),
                bottom: vt(44.0),
            },
            s.fonts[F_CAP],
            C_DIM,
            DT_RIGHT | DT_VCENTER,
        );

        // Sous-titre
        let subtitle = if s.active {
            if s.keep_screen {
                "Écran allumé, mise en veille bloquée."
            } else {
                "Écran libre, mise en veille du PC bloquée."
            }
        } else {
            "Veille et extinction de l'écran normales."
        };
        draw_text(
            mem,
            subtitle,
            RECT {
                left: px(28.0),
                top: vt(54.0),
                right: w - px(28.0),
                bottom: vt(74.0),
            },
            s.fonts[F_SUB],
            C_MUTED,
            DT_LEFT | DT_VCENTER,
        );

        // Grand affichage : temps restant (minuteur) ou temps écoulé
        let (big, caption, big_col) = if s.active {
            if s.timer_min > 0 {
                let rem_ms = s.deadline.saturating_sub(now);
                let rem_s = rem_ms.div_ceil(1000);
                (
                    format_elapsed(rem_s),
                    "Arrêt automatique à la fin du minuteur".to_string(),
                    C_TEXT,
                )
            } else {
                let secs = now.saturating_sub(s.started) / 1000;
                (
                    format_elapsed(secs),
                    "Illimité · jusqu'à arrêt manuel".to_string(),
                    C_TEXT,
                )
            }
        } else if s.stopped_by_timer {
            (
                "00:00:00".to_string(),
                "Minuteur terminé — protection désactivée".to_string(),
                C_TIMER_OFF,
            )
        } else if s.timer_min > 0 {
            (
                format_elapsed(s.timer_min as u64 * 60),
                "Minuteur armé — démarre à l'activation".to_string(),
                C_TIMER_OFF,
            )
        } else {
            (
                "00:00:00".to_string(),
                "Aucune protection active".to_string(),
                C_TIMER_OFF,
            )
        };
        draw_text(
            mem,
            &big,
            RECT {
                left: 0,
                top: vt(84.0),
                right: w,
                bottom: vt(142.0),
            },
            s.fonts[F_BIG],
            big_col,
            DT_CENTER | DT_VCENTER,
        );
        draw_text(
            mem,
            &caption,
            RECT {
                left: 0,
                top: vt(146.0),
                right: w,
                bottom: vt(164.0),
            },
            s.fonts[F_CAP],
            C_DIM,
            DT_CENTER | DT_VCENTER,
        );

        // Carte des réglages
        let card = s.card;
        fill_round_rect(
            mem,
            card.left,
            card.top,
            card.right,
            card.bottom,
            px(14.0),
            C_CARD,
        );

        // Ligne 1 : « Garder l'écran allumé » + interrupteur
        draw_text(
            mem,
            "Garder l'écran allumé",
            RECT {
                left: px(36.0),
                top: s.sw.top,
                right: s.sw.left - px(20.0),
                bottom: s.sw.bottom,
            },
            s.fonts[F_SUB],
            C_TEXT_SOFT,
            DT_LEFT | DT_VCENTER,
        );
        {
            let sw = s.sw;
            let radius = (sw.bottom - sw.top) / 2;
            let sw_col = if s.keep_screen {
                if s.hover == H_SWITCH {
                    C_SW_ON_HOVER
                } else {
                    C_SW_ON
                }
            } else if s.hover == H_SWITCH {
                C_SW_OFF_HOVER
            } else {
                C_SW_OFF
            };
            fill_round_rect(mem, sw.left, sw.top, sw.right, sw.bottom, radius, sw_col);
            let knob_r = radius - px(4.0);
            let kcx = if s.keep_screen {
                sw.right - radius
            } else {
                sw.left + radius
            };
            let kcy = (sw.top + sw.bottom) / 2;
            let knob_col = if s.keep_screen { C_KNOB_ON } else { C_KNOB_OFF };
            fill_ellipse(
                mem,
                kcx - knob_r,
                kcy - knob_r,
                kcx + knob_r,
                kcy + knob_r,
                knob_col,
            );
        }

        // Ligne 2 : « Minuteur » + réglage − valeur +
        draw_text(
            mem,
            "Minuteur",
            RECT {
                left: px(36.0),
                top: s.minus.top,
                right: s.minus.left - px(8.0),
                bottom: s.minus.bottom,
            },
            s.fonts[F_SUB],
            C_TEXT_SOFT,
            DT_LEFT | DT_VCENTER,
        );
        {
            let minus = s.minus;
            let plus = s.plus;
            let m_col = if s.hover == H_MINUS {
                C_STEP_HOVER
            } else {
                C_STEP
            };
            let p_col = if s.hover == H_PLUS {
                C_STEP_HOVER
            } else {
                C_STEP
            };
            fill_ellipse(mem, minus.left, minus.top, minus.right, minus.bottom, m_col);
            fill_ellipse(mem, plus.left, plus.top, plus.right, plus.bottom, p_col);
            draw_text(
                mem,
                "−",
                minus,
                s.fonts[F_BTN],
                C_TEXT_SOFT,
                DT_CENTER | DT_VCENTER,
            );
            draw_text(
                mem,
                "+",
                plus,
                s.fonts[F_BTN],
                C_TEXT_SOFT,
                DT_CENTER | DT_VCENTER,
            );

            let val_txt = timer_label(s.timer_min);
            let val_col = if s.timer_min == 0 { C_MUTED } else { C_TEXT };
            let val_rect = RECT {
                left: minus.right,
                top: minus.top,
                right: plus.left,
                bottom: minus.bottom,
            };
            draw_text(
                mem,
                &val_txt,
                val_rect,
                s.fonts[F_VALUE],
                val_col,
                DT_CENTER | DT_VCENTER,
            );
        }

        // Bouton principal
        let br = s.btn;
        let (btn_bg, btn_fg, btn_label) = if s.active {
            if s.pressed {
                (C_DARK_PRESS, C_RED, "Désactiver")
            } else if s.hover == H_MAIN {
                (C_DARK_HOVER, C_RED, "Désactiver")
            } else {
                (C_DARK_BTN, C_TEXT_SOFT, "Désactiver")
            }
        } else if s.pressed {
            (C_BLUE_PRESS, C_WHITE, "Activer")
        } else if s.hover == H_MAIN {
            (C_BLUE_HOVER, C_WHITE, "Activer")
        } else {
            (C_BLUE, C_WHITE, "Activer")
        };
        fill_round_rect(mem, br.left, br.top, br.right, br.bottom, px(25.0), btn_bg);
        draw_text(
            mem,
            btn_label,
            br,
            s.fonts[F_BTN],
            btn_fg,
            DT_CENTER | DT_VCENTER,
        );

        // Note de bas de fenêtre
        draw_text(
            mem,
            "Fermer la fenêtre rétablit la mise en veille.",
            RECT {
                left: 0,
                top: vt(352.0),
                right: w,
                bottom: vt(370.0),
            },
            s.fonts[F_HINT],
            C_FAINT,
            DT_CENTER | DT_VCENTER,
        );
    }

    BitBlt(hdc, 0, 0, w, h, mem, 0, 0, SRCCOPY);
    SelectObject(mem, old_bmp);
    DeleteObject(bmp);
    DeleteDC(mem);
    EndPaint(hwnd, &ps);
}

// ---------- Logique ----------
unsafe fn error_box(hwnd: HWND, msg: &str) {
    let text = to_wide_nul(msg);
    let cap = to_wide_nul(WINDOW_TITLE);
    MessageBoxW(hwnd, text.as_ptr(), cap.as_ptr(), MB_OK | MB_ICONERROR);
}

/// Applique les drapeaux d'exécution selon l'état (actif + écran oui/non).
unsafe fn apply_flags(s: &AppState) -> bool {
    let mut flags = ES_CONTINUOUS | ES_SYSTEM_REQUIRED;
    if s.keep_screen {
        flags |= ES_DISPLAY_REQUIRED;
    }
    SetThreadExecutionState(flags) != 0
}

unsafe fn set_active(hwnd: HWND, active: bool) {
    let s = state_mut(hwnd);
    if s.active == active {
        return;
    }
    if active {
        if !apply_flags(s) {
            error_box(hwnd, "Impossible de désactiver la mise en veille.");
            return;
        }
        let now = GetTickCount64();
        s.active = true;
        s.started = now;
        s.stopped_by_timer = false;
        s.deadline = if s.timer_min > 0 {
            now + s.timer_min as u64 * 60_000
        } else {
            0
        };
        SetTimer(hwnd, TIMER_ID, 250, null());
    } else {
        SetThreadExecutionState(ES_CONTINUOUS);
        s.active = false;
        s.started = 0;
        s.deadline = 0;
        KillTimer(hwnd, TIMER_ID);
    }
    InvalidateRect(hwnd, null(), 1);
}

unsafe fn toggle(hwnd: HWND) {
    let active = state_mut(hwnd).active;
    if active {
        state_mut(hwnd).stopped_by_timer = false;
    }
    set_active(hwnd, !active);
}

/// Fin de minuteur : on relâche la veille et on repasse inactif.
unsafe fn auto_stop(hwnd: HWND) {
    SetThreadExecutionState(ES_CONTINUOUS);
    let s = state_mut(hwnd);
    s.active = false;
    s.started = 0;
    s.deadline = 0;
    s.stopped_by_timer = true;
    s.pressed = false;
    KillTimer(hwnd, TIMER_ID);
    InvalidateRect(hwnd, null(), 1);
}

unsafe fn toggle_keep_screen(hwnd: HWND) {
    let s = state_mut(hwnd);
    let old = s.keep_screen;
    s.keep_screen = !old;
    if s.active && !apply_flags(s) {
        s.keep_screen = old;
        error_box(
            hwnd,
            "Impossible de modifier la portée du maintien en éveil.",
        );
        return;
    }
    InvalidateRect(hwnd, null(), 0);
}

unsafe fn change_timer(hwnd: HWND, dir: i32) {
    let s = state_mut(hwnd);
    let newv = step_timer_index(s.timer_min, dir);
    if newv == s.timer_min {
        return;
    }
    s.timer_min = newv;
    s.stopped_by_timer = false;
    if s.active {
        s.deadline = if newv > 0 {
            GetTickCount64() + newv as u64 * 60_000
        } else {
            0
        };
    }
    InvalidateRect(hwnd, null(), 0);
}

// ---------- Boucle de messages ----------
unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: UINT,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_CREATE => {
            let cs = &*(lparam as *const CREATESTRUCTW);
            let ptr = cs.lpCreateParams as *mut AppState;
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, ptr as isize);
            let s = &mut *ptr;
            s.dpi = get_dpi(hwnd);
            let mut cr = RECT::default();
            GetClientRect(hwnd, &mut cr);
            s.client_w = (cr.right - cr.left).max(1);
            s.client_h = (cr.bottom - cr.top).max(1);
            recompute_layout(s);
            build_fonts(s);
            apply_dwm(hwnd, true);
            0
        }
        WM_GETMINMAXINFO => {
            let mmi = &mut *(lparam as *mut MINMAXINFO);
            let dpi = {
                let ptr = state_ptr(hwnd);
                if ptr.is_null() {
                    get_dpi(hwnd)
                } else {
                    (*ptr).dpi
                }
            };
            let sc = dpi as f32 / 96.0;
            let mut rc = RECT {
                left: 0,
                top: 0,
                right: (MIN_W as f32 * sc).round() as i32,
                bottom: (CLIENT_H as f32 * sc).round() as i32,
            };
            AdjustWindowRectEx(&mut rc, WINDOW_STYLE, 0, WS_EX_APPWINDOW);
            mmi.ptMinTrackSize.x = rc.right - rc.left;
            mmi.ptMinTrackSize.y = rc.bottom - rc.top;
            0
        }
        WM_SIZE => {
            if wparam != SIZE_MINIMIZED {
                let ptr = state_ptr(hwnd);
                if !ptr.is_null() {
                    let s = &mut *ptr;
                    let mut cr = RECT::default();
                    GetClientRect(hwnd, &mut cr);
                    s.client_w = (cr.right - cr.left).max(1);
                    s.client_h = (cr.bottom - cr.top).max(1);
                    recompute_layout(s);
                    let is_max = wparam == SIZE_MAXIMIZED;
                    if is_max != s.maximized {
                        s.maximized = is_max;
                        apply_dwm(hwnd, !is_max);
                    }
                    InvalidateRect(hwnd, null(), 0);
                }
            }
            0
        }
        WM_PAINT => {
            paint(hwnd);
            0
        }
        WM_ERASEBKGND => 1,
        WM_TIMER => {
            if wparam == TIMER_ID {
                let ptr = state_ptr(hwnd);
                if !ptr.is_null() {
                    let s = &*ptr;
                    if s.active && s.timer_min > 0 && GetTickCount64() >= s.deadline {
                        auto_stop(hwnd);
                    } else if s.active {
                        InvalidateRect(hwnd, null(), 0);
                    }
                }
            }
            0
        }
        WM_SETCURSOR => {
            let hit = (lparam & 0xFFFF) as u32;
            if hit == HTCLIENT {
                let ptr = state_ptr(hwnd);
                let mut pt = POINT::default();
                GetCursorPos(&mut pt);
                ScreenToClient(hwnd, &mut pt);
                let over = !ptr.is_null() && hit_target(&*ptr, pt.x, pt.y) != H_NONE;
                let cur = if over {
                    LoadCursorW(null_mut(), IDC_HAND as PCWSTR)
                } else {
                    LoadCursorW(null_mut(), IDC_ARROW as PCWSTR)
                };
                SetCursor(cur);
                1
            } else {
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
        }
        WM_MOUSEMOVE => {
            let x = (lparam & 0xFFFF) as i16 as i32;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            let s = state_mut(hwnd);
            let target = hit_target(s, x, y);
            if target != s.hover {
                s.hover = target;
                if target != H_NONE {
                    let mut tme = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    TrackMouseEvent(&mut tme);
                }
                InvalidateRect(hwnd, null(), 0);
            }
            0
        }
        WM_MOUSELEAVE => {
            let s = state_mut(hwnd);
            if s.hover != H_NONE {
                s.hover = H_NONE;
                InvalidateRect(hwnd, null(), 0);
            }
            0
        }
        WM_LBUTTONDOWN => {
            let x = (lparam & 0xFFFF) as i16 as i32;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            let target = {
                let s = state_mut(hwnd);
                let t = hit_target(s, x, y);
                s.hover = t;
                if t == H_MAIN {
                    s.pressed = true;
                    SetCapture(hwnd);
                }
                t
            };
            match target {
                H_MAIN => {
                    InvalidateRect(hwnd, null(), 0);
                }
                H_SWITCH => toggle_keep_screen(hwnd),
                H_MINUS => change_timer(hwnd, -1),
                H_PLUS => change_timer(hwnd, 1),
                _ => {}
            }
            0
        }
        WM_LBUTTONUP => {
            let x = (lparam & 0xFFFF) as i16 as i32;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            let fire = {
                let s = state_mut(hwnd);
                let was = s.pressed;
                s.pressed = false;
                was && hit_target(s, x, y) == H_MAIN
            };
            if fire {
                ReleaseCapture();
                toggle(hwnd);
            } else {
                InvalidateRect(hwnd, null(), 0);
            }
            0
        }
        WM_CAPTURECHANGED => {
            let s = state_mut(hwnd);
            if s.pressed {
                s.pressed = false;
                InvalidateRect(hwnd, null(), 0);
            }
            0
        }
        WM_KEYDOWN => {
            if wparam == VK_SPACE || wparam == VK_RETURN {
                toggle(hwnd);
                0
            } else {
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
        }
        WM_DPICHANGED => {
            let new_dpi = (wparam & 0xFFFF) as u32;
            let s = state_mut(hwnd);
            s.dpi = new_dpi;
            recompute_layout(s);
            build_fonts(s);
            let prc = lparam as *const RECT;
            if !prc.is_null() {
                let r = *prc;
                SetWindowPos(
                    hwnd,
                    null_mut(),
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            } else {
                let mut cr = RECT::default();
                GetClientRect(hwnd, &mut cr);
                s.client_w = (cr.right - cr.left).max(1);
                s.client_h = (cr.bottom - cr.top).max(1);
                recompute_layout(s);
            }
            InvalidateRect(hwnd, null(), 1);
            0
        }
        WM_CLOSE => {
            DestroyWindow(hwnd);
            0
        }
        WM_DESTROY => {
            let ptr = state_ptr(hwnd);
            if !ptr.is_null() {
                let s = &mut *ptr;
                SetThreadExecutionState(ES_CONTINUOUS);
                s.active = false;
                KillTimer(hwnd, TIMER_ID);
                for f in s.fonts.iter() {
                    if !f.is_null() {
                        DeleteObject(*f);
                    }
                }
                drop(Box::from_raw(ptr));
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            }
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn run() {
    setup_dpi_awareness();

    let hinstance = GetModuleHandleW(null());
    let class_w = to_wide_nul(CLASS_NAME);
    let title_w = to_wide_nul(WINDOW_TITLE);

    // Icône embarquée (groupe d'icônes ID 1) ; repli sur l'icône système.
    let mut hicon = LoadIconW(hinstance, ICON_RESOURCE_ID as PCWSTR);
    if hicon.is_null() {
        hicon = LoadIconW(null_mut(), IDI_APPLICATION as PCWSTR);
    }
    let mut hicon_sm = LoadImageW(
        hinstance,
        ICON_RESOURCE_ID as PCWSTR,
        IMAGE_ICON,
        GetSystemMetrics(SM_CXSMICON),
        GetSystemMetrics(SM_CYSMICON),
        LR_DEFAULTCOLOR,
    );
    if hicon_sm.is_null() {
        hicon_sm = LoadIconW(null_mut(), IDI_APPLICATION as PCWSTR);
    }

    let wc = WNDCLASSEXW {
        cbSize: size_of::<WNDCLASSEXW>() as u32,
        style: 0,
        lpfnWndProc: Some(wnd_proc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinstance,
        hIcon: hicon,
        hCursor: LoadCursorW(null_mut(), IDC_ARROW as PCWSTR),
        hbrBackground: null_mut(),
        lpszMenuName: null(),
        lpszClassName: class_w.as_ptr(),
        hIconSm: hicon_sm,
    };
    RegisterClassExW(&wc);

    let style = WINDOW_STYLE;
    // Taille cliente au lancement = largeur minimale, en px physiques selon le DPI système (150 % → ×1,5).
    let sc = get_system_dpi() as f32 / 96.0;
    let cw = (MIN_W as f32 * sc).round() as i32;
    let ch = (CLIENT_H as f32 * sc).round() as i32;
    let mut rc = RECT {
        left: 0,
        top: 0,
        right: cw,
        bottom: ch,
    };
    AdjustWindowRectEx(&mut rc, style, 0, 0);
    let ww = rc.right - rc.left;
    let wh = rc.bottom - rc.top;
    let sx = (GetSystemMetrics(SM_CXSCREEN) - ww) / 2;
    let sy = ((GetSystemMetrics(SM_CYSCREEN) - wh) / 2 - 30).max(0);

    let state = Box::into_raw(Box::new(AppState::new()));
    let hwnd = CreateWindowExW(
        WS_EX_APPWINDOW,
        class_w.as_ptr(),
        title_w.as_ptr(),
        style,
        sx,
        sy,
        ww,
        wh,
        null_mut(),
        null_mut(),
        hinstance,
        state as *mut c_void,
    );
    if hwnd.is_null() {
        drop(Box::from_raw(state));
        return;
    }

    ShowWindow(hwnd, SW_SHOW);
    // Si le lanceur a imposé un état minimisé/caché (STARTUPINFO), on force l'affichage.
    ShowWindow(hwnd, SW_SHOWNORMAL);
    UpdateWindow(hwnd);

    let mut msg: MSG = zeroed();
    while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
}

fn main() {
    unsafe { run() }
}
