//! Os efeitos de verdade no sistema: som, início com o sistema, esconder a
//! janela e o ícone na bandeja.

use std::cell::RefCell;
use std::rc::Rc;

use auto_launch::AutoLaunchBuilder;
use gpui_kit::*;
use gpui_tray::{Icon, Tray};

use super::host::{Effects, TrayCommand, TrayModel};

actions!(
    scriba_tray,
    [OpenApp, ToggleTimer, TogglePomodoro, TrayStatus, QuitApp]
);

const ICON_SIZE: u32 = 32;

/// Um quadrado arredondado com duas linhas de texto: legível em 16 px.
fn icon_pixels() -> Vec<u8> {
    let size = ICON_SIZE as i32;
    let mut pixels = Vec::with_capacity((ICON_SIZE * ICON_SIZE * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let radius = 7;
            let dx = (radius - x).max(x - (size - 1 - radius)).max(0);
            let dy = (radius - y).max(y - (size - 1 - radius)).max(0);
            let inside = dx * dx + dy * dy <= radius * radius;
            let line = ((9..13).contains(&y) && (8..24).contains(&x))
                || ((19..23).contains(&y) && (8..19).contains(&x));
            let color: [u8; 4] = match (inside, line) {
                (false, _) => [0, 0, 0, 0],
                (true, true) => [255, 255, 255, 255],
                (true, false) => [64, 110, 220, 255],
            };
            pixels.extend_from_slice(&color);
        }
    }
    pixels
}

#[derive(Default)]
pub(super) struct SystemEffects {
    tray: RefCell<Option<Tray>>,
    model: Rc<RefCell<TrayModel>>,
    /// A bandeja já falhou: não tentar a cada segundo.
    failed: std::cell::Cell<bool>,
}

fn menu(model: &TrayModel) -> Vec<MenuItem> {
    let mut items = Vec::new();
    for item in &model.items {
        let label = item.label.clone();
        let entry = match item.command {
            TrayCommand::Open => MenuItem::action(label, OpenApp),
            TrayCommand::ToggleTimer => MenuItem::action(label, ToggleTimer),
            TrayCommand::TogglePomodoro => MenuItem::action(label, TogglePomodoro),
            TrayCommand::Status => MenuItem::action(label, TrayStatus),
            TrayCommand::Quit => {
                items.push(MenuItem::separator());
                MenuItem::action(label, QuitApp)
            }
        };
        items.push(entry.disabled(!item.enabled));
    }
    items
}

impl SystemEffects {
    fn build(&self, cx: &mut App) -> Option<Tray> {
        let icon = Icon::from_rgba(icon_pixels(), ICON_SIZE, ICON_SIZE)
            .build()
            .ok()?;
        let model = self.model.clone();
        let result = Tray::builder()
            .icon(icon)
            .tooltip(self.model.borrow().tooltip.clone())
            .on_activate(OpenApp)
            .menu(move |_| menu(&model.borrow()))
            .build(cx);
        match result {
            Ok(tray) => Some(tray),
            Err(error) => {
                eprintln!("scriba: sem ícone na bandeja: {error}");
                None
            }
        }
    }
}

impl Effects for SystemEffects {
    fn play_sound(&self) {
        #[cfg(windows)]
        {
            use windows_sys::Win32::Media::Audio::{
                PlaySoundW, SND_ALIAS, SND_ASYNC, SND_NODEFAULT,
            };
            let alias: Vec<u16> = "SystemNotification\0".encode_utf16().collect();
            // SAFETY: o texto termina em zero e vive até a chamada voltar; com
            // SND_ASYNC o sistema copia o nome do alias antes disso.
            unsafe {
                PlaySoundW(
                    alias.as_ptr(),
                    std::ptr::null_mut(),
                    SND_ALIAS | SND_ASYNC | SND_NODEFAULT,
                );
            }
        }
        #[cfg(target_os = "linux")]
        {
            // Melhor esforço: sem o programa, fica sem som.
            if let Ok(mut child) = std::process::Command::new("canberra-gtk-play")
                .args(["-i", "message"])
                .spawn()
            {
                std::thread::spawn(move || child.wait());
            }
        }
    }

    fn set_autostart(&self, enabled: bool) -> Result<(), String> {
        let path = std::env::current_exe().map_err(|error| error.to_string())?;
        let path = path.to_str().ok_or("caminho do executável não é UTF-8")?;
        let launch = AutoLaunchBuilder::new()
            .set_app_name("Scriba")
            .set_app_path(path)
            .build()
            .map_err(|error| error.to_string())?;
        if enabled {
            launch.enable()
        } else {
            launch.disable()
        }
        .map_err(|error| error.to_string())
    }

    #[cfg(windows)]
    fn hide_window(&self, window: &mut Window) -> bool {
        use windows_sys::Win32::UI::WindowsAndMessaging::{SW_HIDE, SW_MINIMIZE, ShowWindow};
        let Some(hwnd) = hwnd(window) else {
            return false;
        };
        // Minimizada antes de escondida: assim o `activate_window` do shell (que
        // só restaura janelas minimizadas) também a traz de volta.
        // SAFETY: o identificador é o da própria janela, nesta thread.
        unsafe {
            ShowWindow(hwnd, SW_MINIMIZE);
            ShowWindow(hwnd, SW_HIDE);
        }
        true
    }

    #[cfg(not(windows))]
    fn hide_window(&self, window: &mut Window) -> bool {
        window.minimize_window();
        true
    }

    fn show_window(&self, window: &mut Window) {
        #[cfg(windows)]
        {
            use windows_sys::Win32::UI::WindowsAndMessaging::{
                IsIconic, SW_RESTORE, SW_SHOW, ShowWindow,
            };
            if let Some(hwnd) = hwnd(window) {
                // SAFETY: idem.
                unsafe {
                    let show = if IsIconic(hwnd) != 0 {
                        SW_RESTORE
                    } else {
                        SW_SHOW
                    };
                    ShowWindow(hwnd, show);
                }
            }
        }
        #[cfg(not(windows))]
        let _ = window;
    }

    fn tray(&self, model: &TrayModel, cx: &mut App) -> bool {
        let changed = {
            let mut current = self.model.borrow_mut();
            let tooltip = current.tooltip != model.tooltip;
            let items = current.items != model.items;
            *current = model.clone();
            (tooltip, items)
        };
        if self.tray.borrow().is_none() {
            if self.failed.get() {
                return false;
            }
            let tray = self.build(cx);
            self.failed.set(tray.is_none());
            let built = tray.is_some();
            *self.tray.borrow_mut() = tray;
            return built;
        }
        if let Some(tray) = self.tray.borrow().as_ref() {
            if changed.0
                && let Err(error) = tray.set_tooltip(Some(model.tooltip.clone()), cx)
            {
                eprintln!("scriba: bandeja: {error}");
            }
            if changed.1
                && let Err(error) = tray.refresh_menu(cx)
            {
                eprintln!("scriba: bandeja: {error}");
            }
        }
        true
    }
}

/// Leva a janela para fora de todas as telas, sem ativá-la. Usado só com
/// `SCRIBA_NO_FOCUS`, para capturas que não podem aparecer sob o cursor de quem
/// usa o computador.
pub fn park_offscreen(window: &Window) {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetSystemMetrics, SM_XVIRTUALSCREEN, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER,
            SetWindowPos,
        };
        if let Some(hwnd) = hwnd(window) {
            // SAFETY: o identificador é o da própria janela, nesta thread.
            unsafe {
                let left = GetSystemMetrics(SM_XVIRTUALSCREEN) - 2400;
                SetWindowPos(
                    hwnd,
                    std::ptr::null_mut(),
                    left,
                    0,
                    0,
                    0,
                    SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOZORDER,
                );
            }
        }
    }
    #[cfg(not(windows))]
    let _ = window;
}

#[cfg(windows)]
fn hwnd(window: &Window) -> Option<windows_sys::Win32::Foundation::HWND> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match HasWindowHandle::window_handle(window).ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => Some(handle.hwnd.get() as _),
        _ => None,
    }
}
