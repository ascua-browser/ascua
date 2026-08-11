//! Única frontera con webview2-com/windows (regla de Arquitectura.md):
//! creación de environment/controllers y helpers COM. Nada de egui ni SQLite aquí.

use std::sync::mpsc;

use webview2_com::Microsoft::Web::WebView2::Win32::{
    CreateCoreWebView2EnvironmentWithOptions, ICoreWebView2, ICoreWebView2Controller,
    ICoreWebView2Environment,
};
use webview2_com::{
    CreateCoreWebView2ControllerCompletedHandler, CreateCoreWebView2EnvironmentCompletedHandler,
};
use windows::core::{Error as WinError, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{E_POINTER, HWND, RECT};

pub struct WebView {
    pub controller: ICoreWebView2Controller,
    pub core: ICoreWebView2,
}

pub struct Engine {
    environment: ICoreWebView2Environment,
    hwnd: HWND,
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
        Ok(Self { environment, hwnd })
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

        let core = unsafe {
            controller.SetBounds(bounds)?;
            controller.SetIsVisible(true)?;
            controller.CoreWebView2()?
        };
        navigate(&core, url);
        Ok(WebView { controller, core })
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
