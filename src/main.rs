//! Hellbender: a lightweight Windows browser on top of WebView2.
//!
//! WebView2 callbacks only post a [`UserEvent`]; state changes in the event
//! loop alone, so a callback can never re-enter code that is changing it.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod address;
mod tabs;

use std::{collections::HashMap, error::Error, path::PathBuf};

use serde::{Deserialize, Serialize};
use tabs::{TabId, Tabs};
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoop, EventLoopBuilder, EventLoopProxy},
    window::{Fullscreen, Window, WindowBuilder},
};
use webview2_com::{
    AcceleratorKeyPressedEventHandler, ContainsFullScreenElementChangedEventHandler,
    Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_KEY_EVENT_KIND, COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN, ICoreWebView2Environment,
    },
    SourceChangedEventHandler,
};
use windows::{
    Win32::UI::{
        Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_MENU, VK_SHIFT, VK_TAB},
        WindowsAndMessaging::{MB_ICONERROR, MessageBoxW},
    },
    core::{BOOL, HSTRING, w},
};
use wry::{
    NewWindowResponse, PageLoadEvent, Rect, WebContext, WebView, WebViewBuilder, WebViewBuilderExtWindows,
    WebViewExtWindows,
    dpi::{PhysicalPosition, PhysicalSize},
};

/// Height of the tab strip plus address bar; `ui/index.html` fills it.
const UI_HEIGHT: f64 = 84.0;
const BLANK: &str = "about:blank";

type Result<T> = std::result::Result<T, Box<dyn Error>>;

#[derive(Debug)]
enum UserEvent {
    Ui(UiCommand),
    Shortcut(Shortcut),
    OpenTab(String),
    Title(TabId, String),
    Loading(TabId, bool),
    SourceChanged,
    Fullscreen(TabId, bool),
}

/// Messages from our own tab strip. Web pages have no way to send these.
#[derive(Debug, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
enum UiCommand {
    Ready,
    NewTab,
    Close { id: TabId },
    Activate { id: TabId },
    Go { text: String },
    Back,
    Forward,
    Reload,
}

#[derive(Clone, Copy, Debug)]
enum Shortcut {
    NewTab,
    CloseTab,
    FocusAddress,
    Cycle { forward: bool },
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct UiState<'a> {
    tabs: Vec<UiTab<'a>>,
    active: Option<TabId>,
    url: String,
    can_back: bool,
    can_forward: bool,
}

#[derive(Serialize)]
struct UiTab<'a> {
    id: TabId,
    title: &'a str,
    loading: bool,
}

struct Browser {
    // Fields drop in order: the webviews must go before their parent window.
    views: HashMap<TabId, WebView>,
    ui: WebView,
    window: Window,
    environment: ICoreWebView2Environment,
    proxy: EventLoopProxy<UserEvent>,
    tabs: Tabs,
    shown: Option<TabId>,
    fullscreen: bool,
}

impl Browser {
    fn new(event_loop: &EventLoop<UserEvent>) -> Result<Self> {
        let window = WindowBuilder::new()
            .with_title("Hellbender")
            .with_inner_size(LogicalSize::new(1280.0, 860.0))
            .with_min_inner_size(LogicalSize::new(480.0, 320.0))
            .build(event_loop)?;
        let proxy = event_loop.create_proxy();

        let mut context = WebContext::new(Some(data_dir()?));
        let ipc = proxy.clone();
        let ui = WebViewBuilder::new_with_web_context(&mut context)
            .with_html(include_str!("../ui/index.html"))
            .with_ipc_handler(move |request| match serde_json::from_str(request.body()) {
                Ok(command) => post(&ipc, UserEvent::Ui(command)),
                Err(error) => eprintln!("bad UI message: {error}"),
            })
            // The strip holds the IPC channel, so it may never load anything else.
            .with_navigation_handler(|url| url.starts_with("data:") || url == BLANK)
            .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
            .with_browser_accelerator_keys(false)
            .with_default_context_menus(cfg!(debug_assertions))
            .with_bounds(Rect {
                position: PhysicalPosition::new(0, 0).into(),
                size: PhysicalSize::new(1, 1).into(),
            })
            .build_as_child(&window)?;
        attach_shortcuts(&ui, &proxy)?;

        Ok(Self {
            views: HashMap::new(),
            environment: ui.environment(),
            ui,
            window,
            proxy,
            tabs: Tabs::default(),
            shown: None,
            fullscreen: false,
        })
    }

    fn open_tab(&mut self, url: &str) -> Result<()> {
        let id = self.tabs.open();
        let view = match self.build_view(id, url) {
            Ok(view) => view,
            Err(error) => {
                self.tabs.close(id);
                return Err(error);
            }
        };
        self.views.insert(id, view);
        self.sync()?;
        if url == BLANK { self.focus_address() } else { self.focus_page() }
    }

    fn build_view(&self, id: TabId, url: &str) -> Result<WebView> {
        let (title, popup, load) = (self.proxy.clone(), self.proxy.clone(), self.proxy.clone());
        let view = WebViewBuilder::new()
            .with_environment(self.environment.clone())
            .with_url(url)
            .with_visible(false)
            .with_focused(false)
            .with_hotkeys_zoom(true)
            .with_bounds(self.page_bounds())
            .with_document_title_changed_handler(move |text| post(&title, UserEvent::Title(id, text)))
            .with_on_page_load_handler(move |event, _| {
                post(&load, UserEvent::Loading(id, matches!(event, PageLoadEvent::Started)));
            })
            // ponytail: a sized window.open is a real popup because sign-in flows
            // need window.opener; an unsized one becomes a tab and loses its opener.
            .with_new_window_req_handler(move |url, features| {
                if features.size.is_some() {
                    return NewWindowResponse::Allow;
                }
                post(&popup, UserEvent::OpenTab(url));
                NewWindowResponse::Deny
            })
            .build_as_child(&self.window)?;
        attach_shortcuts(&view, &self.proxy)?;
        attach_page_events(&view, id, &self.proxy)?;
        Ok(view)
    }

    /// Returns `false` once the last tab is gone and the browser should exit.
    fn handle(&mut self, event: UserEvent) -> Result<bool> {
        match event {
            UserEvent::OpenTab(url) => self.open_tab(&url)?,
            UserEvent::Title(id, title) => {
                if let Some(tab) = self.tabs.get_mut(id) {
                    tab.title = title;
                }
            }
            UserEvent::Loading(id, loading) => {
                if let Some(tab) = self.tabs.get_mut(id) {
                    tab.loading = loading;
                }
            }
            UserEvent::Fullscreen(id, fullscreen) => {
                if let Some(tab) = self.tabs.get_mut(id) {
                    tab.fullscreen = fullscreen;
                }
            }
            UserEvent::SourceChanged | UserEvent::Ui(UiCommand::Ready) => {}
            UserEvent::Ui(UiCommand::NewTab) | UserEvent::Shortcut(Shortcut::NewTab) => {
                self.open_tab(BLANK)?;
            }
            UserEvent::Ui(UiCommand::Close { id }) => self.close_tab(id)?,
            UserEvent::Shortcut(Shortcut::CloseTab) => {
                if let Some(id) = self.tabs.active().map(|tab| tab.id) {
                    self.close_tab(id)?;
                }
            }
            UserEvent::Ui(UiCommand::Activate { id }) => {
                self.tabs.activate(id);
                self.sync()?;
                self.focus_page()?;
            }
            UserEvent::Shortcut(Shortcut::Cycle { forward }) => {
                self.tabs.cycle(forward);
                self.sync()?;
                self.focus_page()?;
            }
            UserEvent::Shortcut(Shortcut::FocusAddress) => self.focus_address()?,
            UserEvent::Ui(UiCommand::Go { text }) => {
                if let (Some(url), Some(view)) = (address::resolve(&text), self.active_view()) {
                    view.load_url(&url)?;
                    view.focus()?;
                }
            }
            UserEvent::Ui(UiCommand::Back) => self.active_view().map_or(Ok(()), WebView::go_back)?,
            UserEvent::Ui(UiCommand::Forward) => {
                self.active_view().map_or(Ok(()), WebView::go_forward)?;
            }
            UserEvent::Ui(UiCommand::Reload) => self.active_view().map_or(Ok(()), WebView::reload)?,
        }
        self.sync()?;
        Ok(self.tabs.active().is_some())
    }

    fn close_tab(&mut self, id: TabId) -> Result<()> {
        self.tabs.close(id);
        self.sync()?; // show the neighbour before the old page disappears
        self.views.remove(&id);
        self.focus_page()
    }

    /// Brings the window in line with `tabs`.
    fn sync(&mut self) -> Result<()> {
        let active = self.tabs.active().map(|tab| tab.id);
        let fullscreen = self.tabs.active().is_some_and(|tab| tab.fullscreen);
        if fullscreen != self.fullscreen {
            self.fullscreen = fullscreen;
            self.window.set_fullscreen(fullscreen.then_some(Fullscreen::Borderless(None)));
            self.ui.set_visible(!fullscreen)?;
            self.layout()?;
        }
        if active != self.shown {
            if let Some(view) = self.active_view() {
                view.set_bounds(self.page_bounds())?;
                view.set_visible(true)?;
            }
            if let Some(old) = self.shown.and_then(|id| self.views.get(&id)) {
                old.set_visible(false)?;
            }
            self.shown = active;
        }
        self.render()
    }

    fn render(&self) -> Result<()> {
        let view = self.active_view();
        let url = view.map(WebView::url).transpose()?.unwrap_or_default();
        let state = UiState {
            tabs: self
                .tabs
                .iter()
                .map(|tab| UiTab { id: tab.id, title: &tab.title, loading: tab.loading })
                .collect(),
            active: self.tabs.active().map(|tab| tab.id),
            url: if url == BLANK { String::new() } else { url },
            can_back: view.map(WebView::can_go_back).transpose()?.unwrap_or(false),
            can_forward: view.map(WebView::can_go_forward).transpose()?.unwrap_or(false),
        };
        // JSON is valid JavaScript, so page titles cannot break out of it.
        let script = format!("window.render?.({})", serde_json::to_string(&state)?);
        Ok(self.ui.evaluate_script(&script)?)
    }

    fn layout(&self) -> Result<()> {
        let size = self.window.inner_size();
        if size.width == 0 || size.height == 0 {
            return Ok(()); // minimised
        }
        self.ui.set_bounds(Rect {
            position: PhysicalPosition::new(0, 0).into(),
            size: PhysicalSize::new(size.width, self.ui_height()).into(),
        })?;
        if let Some(view) = self.active_view() {
            view.set_bounds(self.page_bounds())?;
        }
        Ok(())
    }

    fn page_bounds(&self) -> Rect {
        let size = self.window.inner_size();
        let top = if self.fullscreen { 0 } else { self.ui_height() };
        Rect {
            position: PhysicalPosition::new(0, top).into(),
            size: PhysicalSize::new(size.width, size.height.saturating_sub(top)).into(),
        }
    }

    fn ui_height(&self) -> u32 {
        (UI_HEIGHT * self.window.scale_factor()).round() as u32
    }

    fn active_view(&self) -> Option<&WebView> {
        self.views.get(&self.tabs.active()?.id)
    }

    fn focus_address(&self) -> Result<()> {
        self.ui.focus()?;
        Ok(self.ui.evaluate_script("window.focusAddress?.()")?)
    }

    fn focus_page(&self) -> Result<()> {
        Ok(self.active_view().map_or(Ok(()), WebView::focus)?)
    }

    /// WebView2 places its own menus and tooltips by the last position it was told.
    fn notify_moved(&self) -> Result<()> {
        for view in self.active_view().into_iter().chain([&self.ui]) {
            // SAFETY: the controller is alive as long as `view`, on this thread.
            unsafe { view.controller().NotifyParentWindowPositionChanged()? };
        }
        Ok(())
    }
}

fn post(proxy: &EventLoopProxy<UserEvent>, event: UserEvent) {
    // Fails only when the event loop has ended, and then nobody needs the event.
    let _ = proxy.send_event(event);
}

/// Keys pressed inside a webview never reach the window, so listen in each one.
fn attach_shortcuts(view: &WebView, proxy: &EventLoopProxy<UserEvent>) -> Result<()> {
    let proxy = proxy.clone();
    let handler = AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else { return Ok(()) };
        let (mut kind, mut key) = (COREWEBVIEW2_KEY_EVENT_KIND::default(), 0);
        // SAFETY: both out-pointers are valid locals; `args` lives for this call.
        unsafe {
            args.KeyEventKind(&mut kind)?;
            args.VirtualKey(&mut key)?;
        }
        if kind == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN
            && let Some(shortcut) = shortcut(key)
        {
            // SAFETY: `args` lives for this call.
            unsafe { args.SetHandled(true)? };
            post(&proxy, UserEvent::Shortcut(shortcut));
        }
        Ok(())
    }));
    // SAFETY: the controller is live and we are on its thread.
    unsafe { view.controller().add_AcceleratorKeyPressed(&handler, &mut 0)? };
    Ok(())
}

fn shortcut(key: u32) -> Option<Shortcut> {
    // SAFETY: GetKeyState has no preconditions. A negative value means "held".
    let held = |key: u16| unsafe { GetKeyState(key.into()) } < 0;
    // AltGr reports as Ctrl+Alt; it types characters on Hungarian keyboards.
    if !held(VK_CONTROL.0) || held(VK_MENU.0) {
        return None;
    }
    let shift = held(VK_SHIFT.0);
    match u8::try_from(key).ok()? {
        b'T' if !shift => Some(Shortcut::NewTab),
        b'W' if !shift => Some(Shortcut::CloseTab),
        b'L' if !shift => Some(Shortcut::FocusAddress),
        key if u16::from(key) == VK_TAB.0 => Some(Shortcut::Cycle { forward: !shift }),
        _ => None,
    }
}

fn attach_page_events(view: &WebView, id: TabId, proxy: &EventLoopProxy<UserEvent>) -> Result<()> {
    let webview = view.webview();
    let source = proxy.clone();
    // Also fires when a page changes its address without loading, as YouTube does.
    let source_changed = SourceChangedEventHandler::create(Box::new(move |_, _| {
        post(&source, UserEvent::SourceChanged);
        Ok(())
    }));
    let screen = proxy.clone();
    let fullscreen_changed =
        ContainsFullScreenElementChangedEventHandler::create(Box::new(move |sender, _| {
            if let Some(sender) = sender {
                let mut fullscreen = BOOL::default();
                // SAFETY: the out-pointer is a valid local; `sender` lives for this call.
                unsafe { sender.ContainsFullScreenElement(&mut fullscreen)? };
                post(&screen, UserEvent::Fullscreen(id, fullscreen.as_bool()));
            }
            Ok(())
        }));
    // SAFETY: the webview is live and we are on its thread.
    unsafe {
        webview.add_SourceChanged(&source_changed, &mut 0)?;
        webview.add_ContainsFullScreenElementChanged(&fullscreen_changed, &mut 0)?;
    }
    Ok(())
}

fn data_dir() -> Result<PathBuf> {
    if let Some(dir) = std::env::var_os("HELLBENDER_DATA") {
        return Ok(dir.into());
    }
    let base = std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA is not set")?;
    Ok(PathBuf::from(base).join("Hellbender"))
}

fn run() -> Result<()> {
    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let mut browser = Browser::new(&event_loop)?;
    browser.layout()?;
    let start = std::env::args().nth(1).and_then(|arg| address::resolve(&arg));
    browser.open_tab(start.as_deref().unwrap_or(BLANK))?;

    let mut browser = Some(browser);
    event_loop.run(move |event, _, flow| {
        *flow = ControlFlow::Wait;
        let Some(live) = &mut browser else { return };
        let result = match event {
            Event::UserEvent(event) => live.handle(event),
            Event::WindowEvent { window_id, event, .. } if window_id == live.window.id() => match event {
                WindowEvent::CloseRequested => Ok(false),
                WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                    live.layout().map(|()| true)
                }
                WindowEvent::Moved(_) => live.notify_moved().map(|()| true),
                _ => Ok(true),
            },
            _ => Ok(true),
        };
        match result {
            Ok(true) => {}
            Ok(false) => {
                browser = None; // the process exits without dropping, so close pages here
                *flow = ControlFlow::Exit;
            }
            // One failed page call must not take the other tabs down.
            Err(error) => eprintln!("error: {error}"),
        }
    })
}

fn main() {
    if let Err(error) = run() {
        let text = HSTRING::from(format!("A Hellbender nem tudott elindulni:\n{error}"));
        // SAFETY: both strings are valid and null-terminated for the call.
        unsafe { MessageBoxW(None, &text, w!("Hellbender"), MB_ICONERROR) };
        std::process::exit(1);
    }
}
