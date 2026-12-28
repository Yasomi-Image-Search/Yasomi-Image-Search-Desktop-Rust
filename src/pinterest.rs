//! Pinterest's own page, shown inside the app window by the system's WebView2.
use crate::{AppWindow, models::public_https};
use slint::ComponentHandle;
use std::cell::RefCell;
use wry::{
    NewWindowResponse, PermissionResponse, Rect, WebContext, WebView, WebViewBuilder,
    dpi::{PhysicalPosition, PhysicalSize},
};

thread_local! {
    static VIEW: RefCell<Option<WebView>> = const { RefCell::new(None) };
}

/// The page fills the window below the toolbar.
fn bounds(ui: &AppWindow) -> Rect {
    let size = ui.window().size();
    let top = (ui.get_web_top() * ui.window().scale_factor()).round() as u32;
    Rect {
        position: PhysicalPosition::new(0, top).into(),
        size: PhysicalSize::new(size.width, size.height.saturating_sub(top)).into(),
    }
}

pub fn open(ui: &AppWindow, url: &str) -> Result<(), String> {
    let mut context = WebContext::new(Some(crate::storage::data_dir()?.join("webview")));
    let page = ui.as_weak();
    let view = WebViewBuilder::new_with_web_context(&mut context)
        .with_bounds(bounds(ui))
        .with_url(url)
        .with_incognito(true)
        .with_navigation_handler(|url| url == "about:blank" || public_https(&url).is_ok())
        .with_new_window_req_handler(|url, _| {
            if public_https(&url).is_ok() {
                let _ = slint::invoke_from_event_loop(move || {
                    VIEW.with_borrow(|view| {
                        if let Some(view) = view {
                            let _ = view.load_url(&url);
                        }
                    });
                });
            }
            NewWindowResponse::Deny
        })
        .with_permission_handler(|_| PermissionResponse::Deny)
        .with_on_page_load_handler(move |_, url| {
            let host = public_https(&url)
                .ok()
                .and_then(|url| url.host_str().map(str::to_owned))
                .unwrap_or_default();
            let _ = page.upgrade_in_event_loop(move |ui| ui.set_web_host(host.into()));
        })
        .build_as_child(&ui.window().window_handle())
        .map_err(|error| error.to_string())?;
    VIEW.with_borrow_mut(|slot| *slot = Some(view));
    ui.set_show_web(true);
    Ok(())
}

pub fn resize(ui: &AppWindow) {
    VIEW.with_borrow(|view| {
        if let Some(view) = view {
            let _ = view.set_bounds(bounds(ui));
        }
    });
}

pub fn back() {
    VIEW.with_borrow(|view| {
        if let Some(view) = view {
            let _ = view.go_back();
        }
    });
}

pub fn close() {
    drop(VIEW.take());
}
