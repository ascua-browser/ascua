//! Única frontera con webview2-com/windows (regla de Arquitectura.md):
//! creación de environment/controllers, helpers COM y captura de atajos
//! de teclado dentro del WebView (AcceleratorKeyPressed). Nada de egui ni SQLite.

use std::sync::mpsc::{self, Receiver, Sender};

use webview2_com::Microsoft::Web::WebView2::Win32::{
    CreateCoreWebView2EnvironmentWithOptions, COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN,
    COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN, ICoreWebView2, ICoreWebView2Controller,
    ICoreWebView2Environment,
};
use webview2_com::{
    AcceleratorKeyPressedEventHandler, CreateCoreWebView2ControllerCompletedHandler,
    CreateCoreWebView2EnvironmentCompletedHandler,
};
use windows::core::{Error as WinError, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{E_POINTER, HWND, RECT};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_MENU, VK_SHIFT};

/// Atajo capturado dentro del WebView (el teclado vive en su child HWND;
/// sin esto, Ctrl+T y compañía se los come la página).
#[derive(Clone, Copy, Debug)]
pub enum Accel {
    NewTab,
    CloseTab,
    NextTab,
    PrevTab,
    FocusBar,
    History,
    Reload,
    Back,
    Forward,
    GotoTab(usize),
}

pub struct WebView {
    pub controller: ICoreWebView2Controller,
    pub core: ICoreWebView2,
}

pub struct Engine {
    environment: ICoreWebView2Environment,
    hwnd: HWND,
    accel_tx: Sender<Accel>,
    accel_rx: Option<Receiver<Accel>>,
}

impl Engine {
    pub fn new(hwnd: HWND) -> Result<Self, webview2_com::Error> {
        let data_dir = format!(
            "{}\\kaze\\webview2-data",
            std::env::var("APPDATA").unwrap_or_default()
        );
        let data_dir = HSTRING::from(data_dir);

        let (tx, rx) = mpsc::channel();
        CreateCoreWebView2EnvironmentCompletedHandler::wait_for_async_operation(
            Box::new(move |handler| unsafe {
                CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), &data_dir, None, &handler)
                    .map_err(Into::into)
            }),
            Box::new(move |error_code, environment| {
                error_code?;
                tx.send(environment.ok_or_else(|| WinError::from(E_POINTER)))
                    .expect("send environment");
                Ok(())
            }),
        )?;
        let environment: ICoreWebView2Environment = rx.recv().expect("recv environment")?;

        let (accel_tx, accel_rx) = mpsc::channel();
        Ok(Self {
            environment,
            hwnd,
            accel_tx,
            accel_rx: Some(accel_rx),
        })
    }

    /// El app se lleva el receptor una sola vez y lo drena cada frame.
    pub fn take_accel_rx(&mut self) -> Option<Receiver<Accel>> {
        self.accel_rx.take()
    }

    pub fn create_webview(&self, bounds: RECT, url: &str) -> Result<WebView, webview2_com::Error> {
        let (tx, rx) = mpsc::channel();
        let env = self.environment.clone();
        let hwnd = self.hwnd;
        CreateCoreWebView2ControllerCompletedHandler::wait_for_async_operation(
            Box::new(move |handler| unsafe {
                env.CreateCoreWebView2Controller(hwnd, &handler)
                    .map_err(Into::into)
            }),
            Box::new(move |error_code, controller| {
                error_code?;
                tx.send(controller.ok_or_else(|| WinError::from(E_POINTER)))
                    .expect("send controller");
                Ok(())
            }),
        )?;
        let controller: ICoreWebView2Controller = rx.recv().expect("recv controller")?;

        self.hook_accelerators(&controller);

        let core = unsafe {
            controller.SetBounds(bounds)?;
            controller.SetIsVisible(true)?;
            controller.CoreWebView2()?
        };
        navigate(&core, url);
        Ok(WebView { controller, core })
    }

    fn hook_accelerators(&self, controller: &ICoreWebView2Controller) {
        let tx = self.accel_tx.clone();
        let handler = AcceleratorKeyPressedEventHandler::create(Box::new(move |_ctrl, args| {
            let Some(args) = args else { return Ok(()) };
            unsafe {
                let mut kind = Default::default();
                args.KeyEventKind(&mut kind)?;
                if kind != COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN
                    && kind != COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN
                {
                    return Ok(());
                }
                let mut vk = 0u32;
                args.VirtualKey(&mut vk)?;
                let ctrl = (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
                let alt = (GetKeyState(VK_MENU.0 as i32) as u16 & 0x8000) != 0;
                let shift = (GetKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0;

                let accel = match (ctrl, alt, vk) {
                    (true, false, 0x54) => Some(Accel::NewTab),              // Ctrl+T
                    (true, false, 0x57) => Some(Accel::CloseTab),            // Ctrl+W
                    (true, false, 0x09) if shift => Some(Accel::PrevTab),    // Ctrl+Shift+Tab
                    (true, false, 0x09) => Some(Accel::NextTab),             // Ctrl+Tab
                    (true, false, 0x4C) => Some(Accel::FocusBar),            // Ctrl+L
                    (true, false, 0x48) => Some(Accel::History),             // Ctrl+H
                    (true, false, 0x52) => Some(Accel::Reload),              // Ctrl+R
                    (false, false, 0x74) => Some(Accel::Reload),             // F5
                    (false, true, 0x25) => Some(Accel::Back),                // Alt+←
                    (false, true, 0x27) => Some(Accel::Forward),             // Alt+→
                    (true, false, n @ 0x31..=0x39) => {
                        Some(Accel::GotoTab((n - 0x31) as usize))            // Ctrl+1..9
                    }
                    _ => None,
                };
                if let Some(accel) = accel {
                    args.SetHandled(true.into())?;
                    let _ = tx.send(accel);
                }
            }
            Ok(())
        }));
        let mut token: i64 = 0;
        unsafe {
            let _ = controller.add_AcceleratorKeyPressed(&handler, &mut token);
        }
    }
}

pub fn navigate(core: &ICoreWebView2, url: &str) {
    let h = HSTRING::from(url);
    unsafe {
        let _ = core.Navigate(PCWSTR(h.as_ptr()));
    }
}

pub fn source_url(core: &ICoreWebView2) -> String {
    unsafe {
        let mut s = PWSTR::null();
        if core.Source(&mut s).is_ok() {
            webview2_com::take_pwstr(s)
        } else {
            String::new()
        }
    }
}

pub fn document_title(core: &ICoreWebView2) -> String {
    unsafe {
        let mut s = PWSTR::null();
        if core.DocumentTitle(&mut s).is_ok() {
            webview2_com::take_pwstr(s)
        } else {
            String::new()
        }
    }
}
