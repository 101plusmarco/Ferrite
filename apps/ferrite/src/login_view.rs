//! The login screen: Discord's real login page in an embedded webview
//! (WebView2 on Windows). Adapted from Serein's `LoginView`
//! (crates/platform/src/lib.rs), MIT OR Apache-2.0.
//!
//! The page is incognito (nothing persists), navigation is locked to
//! discord.com and hCaptcha, links that lead elsewhere open in the browser,
//! downloads are refused, and the token only comes back over IPC messages
//! carrying a random per-session prefix.

use eframe::egui;
use std::sync::mpsc::{sync_channel, Receiver};
use wry::dpi::{PhysicalPosition, PhysicalSize};
use wry::raw_window_handle::HasWindowHandle;
use wry::{WebView, WebViewBuilder};

pub struct LoginView {
    view: WebView,
    tokens: Receiver<String>,
    /// Problems the page reports that need the person's attention.
    notes: Receiver<String>,
    /// Links on the page that lead away from Discord: for the browser.
    links: Receiver<String>,
}

fn https_host(value: &str) -> Option<String> {
    let url = url::Url::parse(value).ok()?;
    (url.scheme() == "https" && url.username().is_empty() && url.password().is_none())
        .then(|| url.host_str().map(str::to_ascii_lowercase))
        .flatten()
}

fn discord_origin(value: &str) -> bool {
    https_host(value).as_deref() == Some("discord.com")
}

fn allowed_navigation(value: &str) -> bool {
    match https_host(value) {
        Some(h) => h == "discord.com" || h == "hcaptcha.com" || h.ends_with(".hcaptcha.com"),
        None => value == "about:blank",
    }
}

/// Scheme + host + path, without query strings or fragments (which can carry
/// secrets): the only form of a page's address that goes to the log or the screen.
pub fn short(url: &str) -> String {
    match url::Url::parse(url) {
        Ok(u) => format!("{}://{}{}", u.scheme(), u.host_str().unwrap_or(""), u.path()).chars().take(120).collect(),
        Err(_) => url.split(['?', '#']).next().unwrap_or("").chars().take(60).collect(),
    }
}

fn bounds(rect: egui::Rect, pixels_per_point: f32) -> wry::Rect {
    wry::Rect {
        position: PhysicalPosition::new((rect.left() * pixels_per_point) as i32, (rect.top() * pixels_per_point) as i32).into(),
        size: PhysicalSize::new((rect.width() * pixels_per_point) as u32, (rect.height() * pixels_per_point) as u32).into(),
    }
}

/// Minimal passkey autofill fix for Windows WebView2 (avoids broken silent
/// conditional mediation so Windows Hello passkey sign-in works).
#[cfg(windows)]
const WINDOWS_PASSKEY_SCRIPT: &str = r#"(() => {
  if (window !== window.top || location.origin !== "https://discord.com") return;
  const cap = "__RUSTCORD_LOGIN_CAPABILITY__";
  const post = kind => msg => { try { window.ipc.postMessage(kind + cap + String(msg).slice(0, 300)); } catch {} };
  const diag = post("diag:");
  const note = post("note:");
  try {
    const zone = Intl.DateTimeFormat().resolvedOptions().timeZone || null;
    window.ipc.postMessage("env:" + cap + JSON.stringify({ languages: [...navigator.languages], zone }));
  } catch {}
  if (window.PublicKeyCredential) {
    try { PublicKeyCredential.isConditionalMediationAvailable = () => Promise.resolve(false); } catch {}
    const caps = PublicKeyCredential.getClientCapabilities;
    if (typeof caps === "function") {
      try { PublicKeyCredential.getClientCapabilities = () => caps.call(PublicKeyCredential).then(c => Object.assign({}, c, { conditionalGet: false })); } catch {}
    }
  }
  if (navigator.credentials && navigator.credentials.get) {
    const get = navigator.credentials.get.bind(navigator.credentials);
    navigator.credentials.get = function(options) {
      const pk = !!(options && options.publicKey);
      if (pk && options.mediation === "conditional") {
        return Promise.reject(new DOMException("Passkey autofill isn't available.", "NotAllowedError"));
      }
      if (pk) diag("passkey: waiting for Windows Hello");
      return get(options).then(r => { if (pk) diag(r ? "passkey accepted" : "passkey: no credential"); return r; }, err => {
        if (pk) {
          const name = err && err.name;
          (name === "NotAllowedError" || name === "AbortError" ? diag : note)("Passkey sign-in failed: " + name + " " + (err && err.message || ""));
        }
        throw err;
      });
    };
  }
})();"#;

#[cfg(windows)]
fn is_discord_api(url: &str) -> bool {
    url::Url::parse(url).is_ok_and(|u| {
        u.scheme() == "https" && u.host_str().is_some_and(|h| h.eq_ignore_ascii_case("discord.com")) && u.path().starts_with("/api/")
    })
}

#[cfg(windows)]
fn is_discord_tracking(url: &str) -> bool {
    let Ok(u) = url::Url::parse(url) else { return false };
    if u.scheme() != "https" || !u.host_str().is_some_and(|h| h.eq_ignore_ascii_case("discord.com")) {
        return false;
    }
    let path = u.path();
    if path == "/error-reporting-proxy" || path.starts_with("/error-reporting-proxy/") {
        return true;
    }
    if let Some(rest) = path.strip_prefix("/api/v") {
        if let Some((_, tail)) = rest.split_once('/') {
            return tail == "science" || tail.starts_with("science/") || tail == "metrics" || tail.starts_with("metrics/");
        }
    }
    false
}

#[cfg(windows)]
fn attach_native_login_handler(view: &WebView, send: std::sync::mpsc::SyncSender<String>, ctx: egui::Context) {
    use std::sync::atomic::{AtomicBool, Ordering};
    use webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL;
    use webview2_com::{take_pwstr, CoTaskMemPWSTR, WebResourceRequestedEventHandler};
    use wry::WebViewExtWindows;

    let webview = view.webview();
    let env = view.environment();
    let filter = CoTaskMemPWSTR::from("https://discord.com/*");
    let delivered = AtomicBool::new(false);
    // SAFETY: `webview` and `env` are valid WebView2 COM interfaces owned by `view`.
    unsafe {
        if webview.AddWebResourceRequestedFilter(*filter.as_ref().as_pcwstr(), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL).is_err() {
            return;
        }
        let mut token = 0i64;
        let handler = WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let Ok(req) = args.Request() else { return Ok(()) };
            let mut uri_raw = Default::default();
            if req.Uri(&mut uri_raw).is_err() {
                return Ok(());
            }
            let uri = take_pwstr(uri_raw);
            if is_discord_tracking(&uri) {
                let reason = CoTaskMemPWSTR::from("No Content");
                let empty = CoTaskMemPWSTR::from("");
                if let Ok(resp) = env.CreateWebResourceResponse(None, 204, *reason.as_ref().as_pcwstr(), *empty.as_ref().as_pcwstr()) {
                    let _ = args.SetResponse(&resp);
                }
                return Ok(());
            }
            if is_discord_api(&uri) {
                if delivered.load(Ordering::Relaxed) {
                    log::info!("login page: post-sign-in request {}", short(&uri));
                } else if let Ok(headers) = req.Headers() {
                    let name = CoTaskMemPWSTR::from("Authorization");
                    let mut val_raw = Default::default();
                    if headers.GetHeader(*name.as_ref().as_pcwstr(), &mut val_raw).is_ok() {
                        let val = take_pwstr(val_raw);
                        if (16..=2048).contains(&val.len()) && !val.chars().any(char::is_whitespace) && !delivered.swap(true, Ordering::AcqRel) {
                            log::info!("login page: signed in via {} (token {})", short(&uri), discord::http::token_tag(&val));
                            let _ = send.try_send(val);
                            ctx.request_repaint();
                        }
                    }
                }
            }
            Ok(())
        }));
        let _ = webview.add_WebResourceRequested(&handler, &mut token);
    }
}

impl LoginView {
    /// `background` shows until the page draws (no white flash). Anything the
    /// page sends wakes `ctx`, so a login is picked up at once.
    pub fn open(parent: &impl HasWindowHandle, ctx: &egui::Context, rect: egui::Rect, pixels_per_point: f32, background: egui::Color32) -> Result<Self, String> {
        #[cfg(target_os = "linux")]
        crate::linux::web_pages_available()?;
        let (send, tokens) = sync_channel(1);
        let (send_note, notes) = sync_channel(16);
        let (send_link, links) = sync_channel(8);
        let capability: String = (0..32).map(|_| format!("{:02x}", rand::random::<u8>())).collect::<String>() + ":";
        let (diag_prefix, note_prefix, env_prefix) = (format!("diag:{capability}"), format!("note:{capability}"), format!("env:{capability}"));
        #[cfg(windows)]
        let script = WINDOWS_PASSKEY_SCRIPT.replace("__RUSTCORD_LOGIN_CAPABILITY__", &capability);
        #[cfg(not(windows))]
        let script = include_str!("login-handoff.js").replace("__RUSTCORD_LOGIN_CAPABILITY__", &capability);
        let nav_link = send_link.clone();
        let (nav_ctx, popup_ctx, ipc_ctx) = (ctx.clone(), ctx.clone(), ctx.clone());
        #[cfg(windows)]
        let native_send = send.clone();
        #[cfg(windows)]
        let initial_url = "about:blank";
        #[cfg(not(windows))]
        let initial_url = "https://discord.com/login";
        let view = WebViewBuilder::new()
            .with_url(initial_url)
            .with_user_agent(discord::fingerprint::user_agent())
            .with_incognito(true)
            .with_devtools(false)
            .with_background_color((background.r(), background.g(), background.b(), 255))
            .with_initialization_script(script)
            .with_navigation_handler(move |url| {
                if allowed_navigation(&url) {
                    return true;
                }
                // A link off Discord (help pages, terms): the browser opens it.
                if crate::embed_view::is_web(&url) {
                    log::info!("login page: opening {} in the browser", short(&url));
                    let _ = nav_link.try_send(url);
                    nav_ctx.request_repaint();
                } else {
                    log::warn!("login page: blocked navigation to {}", short(&url));
                }
                false
            })
            .with_new_window_req_handler(move |url, _| {
                if crate::embed_view::is_web(&url) {
                    log::info!("login page: opening {} in the browser", short(&url));
                    let _ = send_link.try_send(url);
                    popup_ctx.request_repaint();
                } else {
                    log::warn!("login page: blocked popup {}", short(&url));
                }
                wry::NewWindowResponse::Deny
            })
            .with_download_started_handler(|_, _| false)
            .with_ipc_handler(move |request| {
                if !discord_origin(&request.uri().to_string()) || request.body().len() > 2200 {
                    return;
                }
                let body = request.body();
                if let Some(message) = body.strip_prefix(&diag_prefix) {
                    log::info!("login page: {message}");
                } else if let Some(env) = body.strip_prefix(&env_prefix) {
                    // (Taken here, before the token that follows it is.)
                    crate::browser_locale::from_login_page(env);
                } else if let Some(message) = body.strip_prefix(&note_prefix) {
                    log::warn!("login page: {message}");
                    let _ = send_note.try_send(message.to_string());
                    ipc_ctx.request_repaint();
                } else if let Some(token) = body.strip_prefix(&capability) {
                    log::info!("login page: signed in via script (token {})", discord::http::token_tag(token));
                    let _ = send.try_send(token.to_string());
                    ipc_ctx.request_repaint();
                }
            })
            .with_bounds(bounds(rect, pixels_per_point))
            .build_as_child(parent)
            .map_err(|e| format!("Couldn't open Discord's login page: {e}"))?;
        #[cfg(windows)]
        {
            attach_native_login_handler(&view, native_send, ctx.clone());
            let _ = view.load_url("https://discord.com/login");
        }
        Ok(Self { view, tokens, notes, links })
    }

    /// Hide the page and empty it, so Discord's app doesn't go on loading
    /// behind RustCord. Dropping the view afterwards ends its WebView2 processes.
    pub fn retire(&self) {
        log::info!("login page: retired");
        let _ = self.view.set_visible(false);
        let _ = self.view.load_url("about:blank");
    }

    pub fn token(&self) -> Option<String> {
        self.tokens.try_recv().ok()
    }

    /// Latest problem the page reported, if any arrived.
    pub fn note(&self) -> Option<String> {
        self.notes.try_iter().last()
    }

    /// Links clicked on the page that lead away from Discord.
    pub fn links(&self) -> Vec<String> {
        self.links.try_iter().collect()
    }

    pub fn set_bounds(&self, rect: egui::Rect, pixels_per_point: f32) {
        let _ = self.view.set_bounds(bounds(rect, pixels_per_point));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logged_addresses_carry_no_query_or_fragment() {
        assert_eq!(short("https://example.com/cb?code=secret&state=x#token=abc"), "https://example.com/cb");
        assert_eq!(short("not a url?token=abc"), "not a url");
        assert!(short(&format!("https://example.com/{}", "a".repeat(500))).len() <= 120);
    }

    #[test]
    fn only_discord_and_hcaptcha_may_load() {
        assert!(allowed_navigation("https://discord.com/login") && allowed_navigation("https://newassets.hcaptcha.com/x") && allowed_navigation("about:blank"));
        for other in ["http://discord.com/login", "https://discord.com.example.com/", "https://discord.com@example.com/", "https://examplehcaptcha.com/", "file:///C:/x"] {
            assert!(!allowed_navigation(other), "{other}");
        }
        assert!(discord_origin("https://discord.com/api/v9/auth/login") && !discord_origin("https://canary.discord.com.example.com/"));
    }
}
