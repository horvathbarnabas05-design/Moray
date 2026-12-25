//! What sites may use, such as the camera. The engine asks the user and remembers the answers; this lists
//! them and takes them back.

use serde::Serialize;
use webview2_com::{
    GetNonDefaultPermissionSettingsCompletedHandler, Microsoft::Web::WebView2::Win32::*,
    SetPermissionStateCompletedHandler, take_pwstr,
};
use windows::core::{HSTRING, Interface, PWSTR, Result};

#[derive(Debug, Serialize)]
pub struct Permission {
    site: String,
    /// As the engine counts them; `ui/index.html` has the names.
    kind: i32,
    allowed: bool,
}

fn profile(view: &ICoreWebView2) -> Result<ICoreWebView2Profile4> {
    // SAFETY: the view is alive and we are on its thread.
    unsafe { view.cast::<ICoreWebView2_13>()?.Profile()?.cast() }
}

pub fn list(view: &ICoreWebView2, done: impl FnOnce(Vec<Permission>) + 'static) -> Result<()> {
    let handler = GetNonDefaultPermissionSettingsCompletedHandler::create(Box::new(move |result, found| {
        result?;
        let Some(found) = found else { return Ok(()) };
        let (mut count, mut list) = (0, Vec::new());
        // SAFETY: the out-pointers are valid locals; `take_pwstr` frees each string once.
        unsafe {
            found.Count(&mut count)?;
            for at in 0..count {
                let setting = found.GetValueAtIndex(at)?;
                let (mut kind, mut state, mut site) = Default::default();
                setting.PermissionKind(&mut kind)?;
                setting.PermissionState(&mut state)?;
                setting.PermissionOrigin(&mut site as *mut PWSTR)?;
                let allowed = state == COREWEBVIEW2_PERMISSION_STATE_ALLOW;
                list.push(Permission { site: take_pwstr(site), kind: kind.0, allowed });
            }
        }
        list.sort_by(|a, b| (&a.site, a.kind).cmp(&(&b.site, b.kind)));
        done(list);
        Ok(())
    }));
    // SAFETY: the profile is alive and we are on its thread.
    unsafe { profile(view)?.GetNonDefaultPermissionSettings(&handler) }
}

/// The site has to ask again.
pub fn forget(view: &ICoreWebView2, site: &str, kind: i32, done: impl FnOnce() + 'static) -> Result<()> {
    let handler = SetPermissionStateCompletedHandler::create(Box::new(move |result| {
        done();
        result
    }));
    let kind = COREWEBVIEW2_PERMISSION_KIND(kind);
    // SAFETY: the profile is alive, we are on its thread, and the string outlives the call.
    unsafe {
        let state = COREWEBVIEW2_PERMISSION_STATE_DEFAULT;
        profile(view)?.SetPermissionState(kind, &HSTRING::from(site), state, &handler)
    }
}
