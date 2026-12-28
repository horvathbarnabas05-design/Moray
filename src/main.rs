//! Moray: a lightweight Windows browser on top of WebView2.
//!
//! WebView2 callbacks only post a [`UserEvent`]; state changes in the event
//! loop alone, so a callback can never re-enter code that is changing it. The one
//! exception is [`attach_blocker`], which must answer at once and only reads.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod address;
mod apps;
mod backup;
mod block;
mod carry;
mod chrome;
mod cookies;
mod default_browser;
mod downloads;
mod extensions;
mod hide;
mod install;
mod instance;
mod keys;
mod language;
mod memory;
mod passwords;
mod permissions;
mod report;
mod settings;
mod sites;
mod store;
mod strain;
mod tabs;
mod update;

use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, BTreeSet, HashMap},
    error::Error,
    fs::File,
    hash::{BuildHasher, RandomState},
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc, OnceLock,
        atomic::{AtomicU32, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

use adblock::Engine;
use apps::Apps;
use base64::{Engine as _, prelude::BASE64_STANDARD};
use block::Blocker;
use carry::Windows;
use downloads::Downloads;
use hide::Hidden;
use keys::{Key, Shortcut, Taps};
use language::{Language, tr};
use passwords::Login;
use report::{Report, Summary};

use serde::{Deserialize, Serialize};
use settings::{Layout, Reader, Settings, StartParts, Theme};
use sites::{Sites, same_zoom};
use store::{Favourite, Page, Place, SavedTab, SavedWindow, Store, Watch};
use tabs::{Media, Rest, Step, Tab, TabId, Tabs};
use tao::{
    dpi::LogicalSize,
    event::{Event, StartCause},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy, EventLoopWindowTarget},
    platform::windows::{IconExtWindows, WindowExtWindows},
    window::{Fullscreen, Icon, ResizeDirection, UserAttentionType, Window, WindowBuilder},
};
use webview2_com::{
    AcceleratorKeyPressedEventHandler, AddScriptToExecuteOnDocumentCreatedCompletedHandler,
    CallDevToolsProtocolMethodCompletedHandler, CapturePreviewCompletedHandler,
    ContainsFullScreenElementChangedEventHandler, ContextMenuRequestedEventHandler,
    CustomItemSelectedEventHandler, ExecuteScriptCompletedHandler, FaviconChangedEventHandler,
    FindStartCompletedHandler, FocusChangedEventHandler, FrameCreatedEventHandler,
    FrameWebMessageReceivedEventHandler, GetFaviconCompletedHandler,
    IsDocumentPlayingAudioChangedEventHandler,
    Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_JPEG, COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_COMMAND,
        COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG, COREWEBVIEW2_KEY_EVENT_KIND,
        COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN, COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN,
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
        COREWEBVIEW2_PERMISSION_STATE_DENY, COREWEBVIEW2_PRINT_DIALOG_KIND_BROWSER,
        COREWEBVIEW2_PROCESS_FAILED_KIND, COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED,
        COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED, COREWEBVIEW2_WEB_RESOURCE_CONTEXT,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FONT,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_WEBSOCKET,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST,
        COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL, ICoreWebView2, ICoreWebView2_2, ICoreWebView2_3,
        ICoreWebView2_4, ICoreWebView2_8, ICoreWebView2_11, ICoreWebView2_15, ICoreWebView2_16,
        ICoreWebView2_19, ICoreWebView2_20, ICoreWebView2_22, ICoreWebView2_28, ICoreWebView2Environment,
        ICoreWebView2Environment9, ICoreWebView2Environment15, ICoreWebView2Frame2,
        ICoreWebView2PermissionRequestedEventArgs3,
    },
    NewWindowRequestedEventHandler, PermissionRequestedEventHandler, ProcessFailedEventHandler,
    SourceChangedEventHandler, TrySuspendCompletedHandler, WebMessageReceivedEventHandler,
    WebResourceRequestedEventHandler, ZoomFactorChangedEventHandler, take_pwstr,
};
use windows::{
    Win32::Foundation::HWND,
    Win32::Foundation::{POINT, RECT},
    Win32::Graphics::Gdi::{
        ClientToScreen, CombineRgn, CreateRectRgn, CreateRoundRectRgn, DeleteObject, RGN_OR, SetWindowRgn,
    },
    Win32::System::Com::{IStream, STREAM_SEEK_SET},
    Win32::UI::Shell::{SHCreateMemStream, SetCurrentProcessExplicitAppUserModelID},
    Win32::UI::{
        Controls::Dialogs::{
            GetOpenFileNameW, GetSaveFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_OVERWRITEPROMPT,
            OPENFILENAMEW,
        },
        Input::KeyboardAndMouse::{
            GetKeyState, VIRTUAL_KEY, VK_CONTROL, VK_ESCAPE, VK_MENU, VK_SHIFT, VK_TAB,
        },
        WindowsAndMessaging::{
            ASFW_ANY, AllowSetForegroundWindow, AppendMenuW, CreatePopupMenu, CreateWindowExW, DestroyMenu,
            DestroyWindow, GetCursorPos, GetForegroundWindow, HWND_TOP, IDRETRY, IDYES, MB_DEFBUTTON2,
            MB_ICONERROR, MB_ICONINFORMATION, MB_ICONQUESTION, MB_ICONWARNING, MB_RETRYCANCEL, MB_YESNO,
            MENU_ITEM_FLAGS, MESSAGEBOX_RESULT, MESSAGEBOX_STYLE, MF_CHECKED, MF_GRAYED, MF_SEPARATOR,
            MF_STRING, MessageBoxW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetForegroundWindow,
            SetWindowPos, TPM_LEFTALIGN, TPM_NOANIMATION, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTALIGN,
            TRACK_POPUP_MENU_FLAGS, TrackPopupMenu, WS_EX_TOOLWINDOW, WS_POPUP,
        },
    },
    core::{BOOL, HSTRING, Interface, PCWSTR, PWSTR, w},
};
use wry::{
    NewWindowResponse, PageLoadEvent, Rect, WebContext, WebView, WebViewBuilder, WebViewBuilderExtWindows,
    WebViewExtWindows,
    dpi::{PhysicalPosition, PhysicalSize},
};

/// Height of the tab strip plus address bar; `ui/index.html` fills it.
const STRIP_HEIGHT: f64 = 40.0;
const UI_HEIGHT: f64 = 84.0;
/// Of both in one row.
const COMPACT_HEIGHT: f64 = 46.0;
/// Width of the column of tabs, with icons only and with titles.
const SIDE_WIDTH: f64 = 52.0;
const WIDE_SIDE_WIDTH: f64 = 220.0;
/// Height of the password bar and its like.
const EXTRA_BAR_HEIGHT: f64 = 44.0;
/// The settings hold two pictures.
/// Between the two pages of a split, and above them, where a line marks the active one. As in `ui/index.html`.
const SPLIT_GAP: f64 = 8.0;
const SPLIT_MARK: f64 = 2.0;
/// What stays of the bar when only the page shows.
const EDGE: f64 = 2.0;
/// How round the quick search is.
const CORNER: f64 = 14.0;
const PALETTE_PAGES: usize = 8;
/// In bytes; whole pages are for the bookmarks.
const LONGEST_MARK: usize = 20_000;
/// The upper edge of a floating page, with its title.
const QUICK_HEAD: f64 = 40.0;
/// Where the rows about the site end in the main menu.
const SITE_ROWS: usize = 5;
/// One line of the list under the address bar; its last line holds commands.
const ROW_HEIGHT: f64 = 34.0;
const MAX_ROWS: usize = 9;
/// Tabs in the memory list before it scrolls; one more line shows the sum.
const MEMORY_ROWS: usize = 8;
/// Files in the list of downloads before it scrolls.
const DOWNLOAD_ROWS: usize = 8;
/// Companies in the list of the shield before it scrolls.
const SHIELD_ROWS: usize = 6;
/// Bookmarks and recent pages on the start page.
const START_FAVOURITES: usize = 12;
const START_ROWS: usize = 8;
const START_CLOSED: usize = 5;
/// A watched page that has not answered by then is given up.
const LONGEST_LOOK: Duration = Duration::from_secs(60);
/// So many changes of its look a reader view can report; a page that makes them up gets no further.
const READER_ANSWERS: u8 = 60;
const START_REPORT_ROWS: usize = 5;
/// Bytes of a site's icon, and of the picture of a page before the overview makes it small.
const MAX_ICON: usize = 64 * 1024;
const MAX_SHOT: usize = 16 * 1024 * 1024;
const MAX_APP_ICON: usize = 1024 * 1024;
const MAX_BACKGROUND: usize = 8 * 1024 * 1024;
/// Replaces wry's defaults, which switch SmartScreen off and let pages start sound on their own.
/// The first two only keep Edge's own menus off web pages. The last is a newer way of drawing, which
/// took 17 MB more and twice the processor time at the start.
const ENGINE_SWITCHES: &str = "--disable-features=msWebOOUI,msPdfOOUI,SkiaGraphite";
/// Command line switch of a private window.
const PRIVATE: &str = "--private";
/// Command line switches that add Moray to Windows' list of browsers and remove it.
const REGISTER: &str = "--register";
const UNREGISTER: &str = "--unregister";
/// Command line switch that Windows' Settings use to remove the program.
const UNINSTALL: &str = "--uninstall";
/// For the installer that the browser itself has fetched: asks nothing, and waits for it to close.
const UPDATE: &str = "--update";
const BLANK: &str = "about:blank";
/// What a page can ask; its server reads the same in the header `Sec-GPC`.
const NO_SALE: &str = "Object.defineProperty(Navigator.prototype, 'globalPrivacyControl', { get: () => true, configurable: true, enumerable: true })";
/// Asks a page about to sleep what `typed.js` knows, and how far down it is.
const BEFORE_REST: &str = "[window.__morayTyped?.(), scrollY]";
/// The engine draws pictures up to this many pixels; below that it would repeat the page.
const MAX_PICTURE: &str = "16384";

type Shared<T> = Rc<RefCell<T>>;

/// On its way to another window; a released tab has no page.
type MovingTab = (Tab, Option<(WebView, Sender)>);

type Result<T> = std::result::Result<T, Box<dyn Error>>;

/// An event, and the number of the window it is for. A page takes its number along to another window,
/// so nothing it said on the way gets lost.
type Posted = (Arc<AtomicU32>, UserEvent);

/// Stands for the window used last.
const ANY_WINDOW: u32 = 0;

#[derive(Clone)]
struct Sender {
    proxy: EventLoopProxy<Posted>,
    window: Arc<AtomicU32>,
}

impl Sender {
    fn to(&self, window: u32) -> Self {
        Self { proxy: self.proxy.clone(), window: Arc::new(window.into()) }
    }
}

// No `Debug`: `LoginRead` carries a password.
enum UserEvent {
    /// A crash took the whole engine with it, or only what draws our own bar.
    Crashed {
        all: bool,
    },
    Ui(UiCommand),
    Shortcut(Shortcut),
    DoubleCtrl,
    /// The user pressed what is to be a shortcut; `None` if that cannot be one.
    KeyCaught(Option<Key>),
    OpenTab(String),
    /// The user clicked a link with Shift.
    OpenQuick(String),
    /// The user chose this in the menu of a page; and whether a note comes with it.
    Mark(TabId, bool),
    /// What `marks.js` found selected on this page.
    Marked(TabId, String, bool, store::Passage),
    /// Escape was pressed in this page.
    Escape(TabId),
    /// The user wants what the site of this page has stored gone.
    Forget(String),
    /// That is done, or it failed.
    Forgotten(bool),
    /// Another program opened a link while this window was running.
    OpenLink(String),
    Title(TabId, String),
    Loading(TabId, bool),
    /// Whether it is a new page, not just a new address for the old one.
    SourceChanged(TabId, bool),
    Fullscreen(TabId, bool),
    /// The page address when the user asked to save, and what `login.js` found.
    LoginRead(String, String),
    /// Fresh filter lists.
    Filters(Engine),
    /// A page may sleep: whether it holds typed text, and how far down it is.
    Rest(TabId, bool, f64),
    Asleep(TabId, bool),
    /// The icon of this page as a `data:` address.
    Icon(TabId, String, Option<String>),
    Playing(TabId, bool),
    /// What `media.js` says about it, as JSON.
    Media(TabId, String),
    /// An extension that the user chose, ready to be added; or what is wrong with it.
    Unpacked(std::result::Result<extensions::Package, String>),
    ExtensionAdded(windows::core::Result<()>),
    ExtensionsChanged,
    PermissionsChanged,
    Permissions(Vec<permissions::Permission>),
    Extensions(Vec<extensions::Installed>),
    /// The user went into the page.
    Focused(TabId),
    /// A picture of the page the user just left, as a `data:` address.
    Shot(TabId, Option<String>),
    Memory(Vec<memory::Process>),
    /// The user wants the memory of a tab back; and the same two about it.
    Free(TabId, bool, f64),
    NoArticle,
    /// A watched page has loaded, or has said what stands there today.
    WatchLoaded(i64),
    Watched(i64, Option<String>),
    /// The look the user chose in the reader view of this tab, and how many more answers to wait for.
    ReaderLook(TabId, Option<Reader>, u8),
    NoVideo,
    /// What the page with this address and icon says about itself as an app.
    AppFound(String, Option<String>, serde_json::Value),
    /// A picture of the whole page as PNG, with the page's title, and whether its end is missing.
    WholePage(String, Option<(Vec<u8>, bool)>),
    /// The number of a version newer than this one.
    Update(String),
    /// The installer the user asked for, if it has arrived and is ours.
    Updated(Option<PathBuf>),
    /// Classes and ids on a loaded page, or what `picker.js` found, as JSON.
    /// The tab, the address of the page that spoke, and what it said.
    PageNames(TabId, String, String),
    /// The same from `offer.js` in a frame of the page, with the address of the frame.
    FrameLogin(TabId, String, String),
    Zoomed(TabId, String, f64),
    /// Chosen in the menu of a tab.
    Tab(TabId, TabAction),
    /// The page of this tab began one.
    DownloadStarted(TabId),
    /// A download began, ended or stopped.
    DownloadChanged,
    /// The user wants to choose the place of this download.
    AskWhere(u32),
    /// The menu had the keyboard, and nobody has it now.
    MenuClosed,
}

#[derive(Debug)]
enum TabAction {
    Pin,
    Mute,
    Duplicate,
    SaveLater,
    Close,
    CloseOthers {
        only_right: bool,
    },
    NewGroup,
    MoveTo(String),
    NewWindow,
    OtherWindow,
    /// Side by side with the active tab, or with the one before if it is that itself.
    Split,
    Unsplit,
    Gather,
}

/// Two tabs side by side. They show while one of them is active.
struct Split {
    /// The left one, the right one.
    pair: [TabId; 2],
    /// How much of the width the left one gets.
    share: f64,
}

/// The text, how it looks, and what happens when it is chosen.
type MenuRow = (HSTRING, MENU_ITEM_FLAGS, Option<UserEvent>);

fn line() -> MenuRow {
    (HSTRING::new(), MF_SEPARATOR, None)
}

/// Messages from our own tab strip. Web pages have no way to send these.
#[derive(Debug, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
enum UiCommand {
    Ready,
    NewTab,
    ReopenTab,
    /// The start page opens this closed tab itself.
    TakeClosed {
        url: String,
    },
    /// Put the tabs of the same site next to each other.
    Gather,
    ToggleWatch,
    /// All of this page, not only a part of it.
    WatchPage,
    Unwatch {
        id: i64,
    },
    /// The user knows that it changed.
    Calm {
        id: i64,
    },
    PrivateWindow,
    Close {
        id: TabId,
    },
    Activate {
        id: TabId,
    },
    /// The tab was dragged to this place.
    MoveTab {
        id: TabId,
        index: usize,
    },
    /// The tab is dragged outside of the strip; the mouse is at `x` and `y` of our view.
    CarryTab {
        id: TabId,
        x: f64,
        y: f64,
    },
    PutTabDown,
    ToggleMute {
        id: TabId,
    },
    /// A right click on a tab.
    TabMenu {
        id: TabId,
    },
    Menu {
        right: f64,
        bottom: f64,
    },
    Go {
        text: String,
    },
    Back,
    Forward,
    Reload,
    Passwords(PasswordCommand),
    Offer {
        answer: OfferAnswer,
    },
    ToggleBlocking,
    /// What was stopped on this page.
    ToggleShield,
    /// That list is open and wants fresh numbers.
    RefreshShield,
    ToggleBookmark,
    Find,
    /// Show the pages that match what is in the address bar.
    Suggest {
        text: String,
    },
    CloseSuggestions,
    ToggleOverview,
    /// Move `id` to a group and show it, or open an empty tab there.
    NewGroup {
        name: String,
        id: Option<TabId>,
    },
    /// An empty `to` breaks the group up; its tabs go to the usual one.
    RenameGroup {
        from: String,
        to: String,
    },
    /// Put a tab on the reading list and close it.
    SaveLater {
        id: TabId,
    },
    RemoveLater {
        url: String,
    },
    /// Remove a page from history and bookmarks.
    Forget {
        url: String,
        text: String,
    },
    ClearHistory,
    /// Delete what the site in front has stored.
    ForgetSite,
    ToggleHistory,
    /// Show the visited pages that match.
    History {
        text: String,
        limit: usize,
    },
    /// Remove a page from the history only.
    ForgetVisit {
        url: String,
    },
    OpenTab {
        url: String,
    },
    ToggleBookmarks,
    /// Highlight what is selected; and show the list to add a note.
    Mark {
        note: bool,
    },
    ToggleMarks,
    /// Show the highlighted passages.
    Marks,
    Note {
        id: i64,
        text: String,
    },
    Unmark {
        id: i64,
    },
    Bookmarks(BookmarkCommand),
    Extensions(ExtensionCommand),
    /// Show what sites may use.
    Permissions,
    ForgetPermission {
        site: String,
        kind: i32,
    },
    /// Whether the site shown stays light while all others are turned dark.
    ToggleLight,
    ImportBookmarks,
    DefaultBrowser,
    /// Writes what the user would miss into one locked file.
    SaveBackup {
        password: Secret,
    },
    RestoreBackup {
        password: Secret,
    },
    ToggleSettings,
    ToggleMemory,
    /// The memory list is open and wants fresh numbers.
    MeasureMemory,
    FreeTab {
        id: TabId,
    },
    ToggleMedia,
    Media {
        id: TabId,
        action: MediaAction,
    },
    ToggleDownloads,
    /// Something is running, and the bar wants fresh numbers.
    RefreshDownloads,
    Download {
        id: u32,
        action: downloads::Action,
    },
    ClearDownloads,
    ChooseFolder,
    ToggleHiding,
    /// Choose something on the page to hide.
    PickElement,
    RestoreHidden {
        all: bool,
    },
    ToggleReader,
    PictureInPicture,
    /// Gives the site a window of its own, or takes it away.
    ToggleApp,
    ToggleSplit,
    /// Closes the page that floats over the others, or gives it a tab.
    Quick {
        keep: bool,
    },
    /// Where its frame lies in our view.
    QuickBox(Area),
    /// Opens or closes the quick search.
    Palette {
        open: bool,
    },
    /// Where it lies in our view; the rest of the page stays visible.
    PaletteBox(Area),
    /// Show the pages that match.
    PaletteFind {
        text: String,
    },
    MuteAll {
        on: bool,
    },
    /// Background tabs give their memory back sooner, or as usual again.
    ToggleSaver,
    /// Hides our bar, or brings it back.
    ToggleBare,
    /// The mouse came to the hidden bar, or left it.
    Peek {
        on: bool,
    },
    /// The line between the two pages was moved.
    SplitAt {
        share: f64,
    },
    /// The answer of our own view, which drew the icon as base64 PNG.
    AddApp {
        name: String,
        url: String,
        icon: String,
    },
    SaveWholePage,
    Print,
    ShowUpdate,
    /// Make the column of tabs wide or narrow.
    ToggleSide,
    Settings(Settings),
    /// The next key pressed goes to this action; without a name it goes on as usual.
    CatchKey {
        action: Option<String>,
    },
    /// Takes the key from an action.
    DropKey {
        action: String,
    },
    ResetKeys,
    StartParts(StartParts),
    /// A picture for the start page as base64 JPEG, made small by our own view; `None` takes it away.
    Background {
        picture: Option<String>,
    },
    Minimise,
    ToggleMaximised,
    CloseWindow,
    /// Closes every window; they come back at the next start.
    Quit,
    /// The upper edge of the window was grabbed; Windows handles the other three itself.
    ResizeTop,
}

/// The answer to each is the new list.
#[derive(Debug, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
enum BookmarkCommand {
    List,
    Name { url: String, name: String },
    Place { url: String, folder: i64, index: usize },
    Remove { url: String },
    AddFolder { name: String, parent: i64 },
    ChangeFolder { id: i64, name: String, parent: i64 },
    RemoveFolder { id: i64 },
}

/// The answer to each is the new list.
#[derive(Debug, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
enum ExtensionCommand {
    List,
    Add,
    Enable {
        id: String,
        on: bool,
    },
    Remove {
        id: String,
        name: String,
    },
    /// One of its own pages.
    Open {
        url: String,
    },
}

/// The line that can open under the address bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ExtraBar {
    Passwords,
    Settings,
    Memory,
    Hiding,
    /// To choose what to watch.
    Watch,
    /// What changed since the user last looked.
    Changed,
    Offer,
    Shield,
    Downloads,
    Media,
    History,
    Bookmarks,
    Marks,
}

impl ExtraBar {
    /// These are no lines: they fill the window.
    fn is_page(self) -> bool {
        matches!(self, Self::Settings | Self::History | Self::Bookmarks | Self::Marks)
    }
}

#[derive(Debug, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
enum PasswordCommand {
    Toggle,
    Save,
    Fill {
        username: String,
    },
    /// Without a site it is one of the page shown.
    Delete {
        site: Option<String>,
        username: String,
    },
    /// Every site and user, for the settings; no passwords.
    List,
    /// The password of one of them.
    Show {
        site: String,
        username: String,
    },
    Export,
    Import,
}

/// Never shows up in a message or a log.
#[derive(Deserialize)]
struct Secret(String);

impl std::fmt::Debug for Secret {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str("Secret")
    }
}

/// A part of our view.
#[derive(Clone, Copy, Debug, Default, Deserialize)]
struct Area {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum MediaAction {
    Play,
    Pause,
    Next,
    Previous,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum OfferAnswer {
    Save,
    NotNow,
    Never,
}

/// Its version. Asking takes long, and it stays the same while we run.
static ENGINE: OnceLock<String> = OnceLock::new();
static STARTED: OnceLock<Instant> = OnceLock::new();

/// What the settings show beside the choices.
#[derive(Serialize)]
struct About<'a> {
    version: &'static str,
    engine: &'static str,
    windows: String,
    /// Where downloads go.
    folder: String,
    /// The outcome of the last action with the passwords.
    notice: &'a str,
}

#[derive(Serialize)]
struct UiSplit {
    pair: [TabId; 2],
    share: f64,
    /// Whether the two show now.
    open: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct UiState<'a> {
    /// The window belongs to one site.
    app: bool,
    layout: Layout,
    wide_side: bool,
    tabs: Vec<UiTab<'a>>,
    active: Option<TabId>,
    split: Option<UiSplit>,
    group: &'a str,
    url: String,
    /// Of the site, if the bar is to take it.
    colour: Option<[u8; 3]>,
    can_back: bool,
    can_forward: bool,
    passwords: Option<PasswordBar<'a>>,
    offer: Option<UiOffer<'a>>,
    settings: Option<Settings>,
    about: Option<About<'a>>,
    memory: bool,
    /// The list of what plays is open.
    media: bool,
    downloads: bool,
    shield: Option<Summary>,
    hiding: Option<HidingBar>,
    watch: Option<WatchBar>,
    changed: Option<Watch>,
    update: Option<&'a str>,
    updating: bool,
    start: Option<StartPage>,
    overview: bool,
    history: bool,
    marks: bool,
    bookmarks: bool,
    blocking: bool,
    bookmarked: bool,
    private: bool,
    maximised: bool,
    bare: bool,
    palette: bool,
    quick: Option<UiQuick<'a>>,
}

/// The page that floats over the others.
#[derive(Serialize)]
struct UiQuick<'a> {
    title: &'a str,
    url: &'a str,
}

/// What an empty tab shows.
#[derive(Serialize)]
struct StartPage {
    parts: StartParts,
    favourites: Vec<Favourite>,
    later: Vec<Page>,
    watched: Vec<Watch>,
    /// Address and title, the latest first.
    closed: Vec<(String, String)>,
    recent: Vec<Page>,
    report: Summary,
}

#[derive(Serialize)]
struct WatchBar {
    picking: bool,
    /// This page is watched already.
    watched: bool,
}

/// A page loaded only to see whether it changed.
struct Look {
    id: i64,
    part: String,
    site: String,
    view: WebView,
    since: Instant,
}

#[derive(Serialize)]
struct HidingBar {
    /// Hidden on this site.
    count: usize,
    picking: bool,
}

/// One line of the memory list.
#[derive(Serialize)]
struct UiMemory<'a> {
    id: TabId,
    title: &'a str,
    bytes: u64,
    /// Why its memory cannot be freed; `None` if it can.
    keep: Option<String>,
}

#[derive(Serialize)]
struct PasswordBar<'a> {
    /// It opened by itself, because the page asks for a login.
    suggested: bool,
    /// Whose login it is, if the form is in a frame of the page.
    site: Option<String>,
    usernames: Vec<String>,
    notice: &'a str,
}

/// A login that was just used and is not stored like this.
#[derive(Serialize)]
struct UiOffer<'a> {
    site: &'a str,
    username: &'a str,
    /// The user is known here, only the password is new.
    known: bool,
}

#[derive(Serialize)]
struct UiTab<'a> {
    id: TabId,
    title: &'a str,
    /// For the search in the overview and the quick one; empty while both are closed.
    url: &'a str,
    loading: bool,
    rest: Rest,
    pinned: bool,
    group: &'a str,
    playing: bool,
    muted: bool,
    /// Only if there is something to control, and whether it stands.
    media: Option<(bool, &'a Media)>,
}

/// What all windows of the program share. Settings are copies, which `carry.rs` keeps the same.
#[derive(Clone)]
struct Common {
    /// Leaves no trace: the engine keeps nothing on disk, and we store nothing
    /// unless the user asks for it, such as a bookmark or a password.
    private: bool,
    app: bool,
    apps: Rc<RefCell<Apps>>,
    settings: Settings,
    settings_file: PathBuf,
    /// Tells the lists when the setting of that name changes.
    hide_notices: mpsc::Sender<bool>,
    /// The setting of that name, for the pages that are open already.
    ask_where: Rc<Cell<bool>>,
    background_file: PathBuf,
    downloads: Shared<Downloads>,
    /// What to remove from each view when the user switches blocking on or off.
    youtube_scripts: Rc<RefCell<HashMap<TabId, String>>>,
    /// The last frame that spoke of a login form, and its address then.
    login_frame: Rc<RefCell<Option<LoginFrame>>>,
    blocker: Rc<Blocker>,
    report: Rc<RefCell<Report>>,
    hidden: Rc<RefCell<Hidden>>,
    update: Option<String>,
    /// That version is on its way.
    updating: bool,
    password_file: PathBuf,
    sites: Rc<RefCell<Sites>>,
    store: Rc<Store>,
    /// Held by the first process only: that one restores and saves the open tabs.
    session_lock: Rc<Option<File>>,
    session: Rc<RefCell<Session>>,
    /// Address and title of closed tabs, the latest last. Forgotten on exit.
    closed: Rc<RefCell<Vec<(String, String)>>>,
}

#[derive(Default)]
struct Session {
    windows: BTreeMap<u32, SavedWindow>,
    /// The window used last.
    front: u32,
    saved: Vec<SavedWindow>,
}

struct Browser {
    // Fields drop in order: the webviews must go before their parent window.
    views: HashMap<TabId, WebView>,
    ui: WebView,
    /// Unset, it lets the view load its page once more.
    ui_loaded: Rc<Cell<bool>>,
    /// The language the interface was loaded in.
    speaks_english: bool,
    window: Window,
    environment: ICoreWebView2Environment,
    proxy: Sender,
    /// Of each page in `views`.
    senders: HashMap<TabId, Sender>,
    common: Common,
    tabs: Tabs,
    /// Usually the active tab, or both of a split. None while minimised.
    shown: Vec<TabId>,
    /// The active tab at the last `sync`.
    front: Option<TabId>,
    split: Option<Split>,
    /// The quick search is open.
    palette: bool,
    /// A page that floats over the others, not in the strip yet. Its view is in `views`.
    quick: Option<Tab>,
    /// For the page's own full screen or for `bare`.
    fullscreen: bool,
    /// Only the page shows, on the whole screen.
    bare: bool,
    /// What the last layout was for: `bare`, and a page in its own full screen.
    laid_out: (bool, bool),
    /// Our bar is back for a moment.
    peek: bool,
    /// Then no tab is shown, so the active one can sleep too.
    minimised: bool,
    maximised: bool,
    /// The latest one that was neither maximised nor minimised.
    place: Cell<Place>,
    /// The tab where `picker.js` waits for a click.
    picking: Option<TabId>,
    look: Option<Look>,
    /// The login the bar asks about, and whether the user is known there.
    offer: Option<(Login, bool)>,
    /// The tab for which the password bar opened by itself.
    suggested: Option<TabId>,
    /// Where the form of that suggestion is, if it is in a frame.
    suggested_frame: Option<LoginFrame>,
    extra_bar: Option<ExtraBar>,
    notice: String,
    /// Lines shown under the address bar.
    rows: usize,
    /// The active tab is empty, so our own view covers it with the start page.
    start: bool,
    /// The small pictures of all tabs cover the page.
    overview: bool,
}

impl Browser {
    /// `app` is the address of the only site that the window is for.
    fn new(
        target: &EventLoopWindowTarget<Posted>,
        proxy: EventLoopProxy<Posted>,
        private: bool,
        app: Option<&str>,
    ) -> Result<(Self, Vec<SavedWindow>)> {
        let data = data_dir()?;
        let apps = Apps::load(&data);
        let host = app.and_then(block::host).unwrap_or_default();
        let title = match app {
            Some(url) => apps.name(url).unwrap_or(&host),
            None if private => &private_title(),
            None => "Moray",
        };
        if app.is_some() {
            // SAFETY: the string is null-terminated and outlives the call.
            unsafe { SetCurrentProcessExplicitAppUserModelID(&HSTRING::from(apps::id(&host)))? };
        }
        let icon = app.and_then(|url| Icon::from_path(apps.icon(url)?, None).ok());
        let proxy = Sender { proxy, window: Arc::new(next_window().into()) };
        let anywhere = proxy.to(ANY_WINDOW);

        let password_file = data.join("passwords.bin");
        std::fs::create_dir_all(&data)?;
        let store = open_store(&data.join("pages.db"))?;
        let lock = || File::create(data.join("session.lock")).ok().filter(|file| file.try_lock().is_ok());
        let session_lock = if private || app.is_some() { None } else { lock() };
        // The windows of the last run; the first one is the one used last.
        let saved = if session_lock.is_some() { store.session() } else { Ok(Vec::new()) };
        let saved = saved.inspect_err(|error| eprintln!("tabs of the last run: {error}")).unwrap_or_default();
        let place = saved.first().and_then(|window| window.place);
        let window = window_builder(title, icon);
        let window =
            if let Some(place) = place { put(window, target, place) } else { window }.build(target)?;
        let blocker = Rc::new(Blocker::new(data.join("allowed-sites.txt"), !private));
        let filters = anywhere.clone();
        if !private && app.is_none() {
            if session_lock.is_some() {
                let _ = std::fs::remove_dir_all(data.join("update")); // the installer of this very version
            }
            let news = anywhere;
            update::watch(data.join("release.json"), move |version| post(&news, UserEvent::Update(version)));
        }
        let hidden = Hidden::load(&data.join("hidden.json"), !private);
        let sites = Sites::load(&data.join("sites.json"), !private);
        let background_file = data.join("background.jpg");
        let settings_file = data.join("settings.json");
        let settings = Settings::load(&settings_file);
        let hide_notices = block::keep_updated(data.join("filters"), settings.hide_notices, move |engine| {
            post(&filters, UserEvent::Filters(engine))
        });
        // Browsing goes on without it; the tests notice if the engine changes its settings file.
        if let Err(error) = cookies::set(&data, settings.block_cookies, &blocker.allowed()) {
            eprintln!("cookies of other sites: {error}");
        }
        let common = Common {
            private,
            app: app.is_some(),
            apps: Rc::new(RefCell::new(apps)),
            settings,
            settings_file,
            hide_notices,
            background_file,
            downloads: Rc::default(),
            ask_where: Rc::new(Cell::new(settings.ask_where)),
            youtube_scripts: Rc::default(),
            login_frame: Rc::default(),
            blocker,
            report: Rc::default(),
            hidden: Rc::new(RefCell::new(hidden)),
            update: None,
            updating: false,
            password_file,
            sites: Rc::new(RefCell::new(sites)),
            store: Rc::new(store),
            session_lock: Rc::new(session_lock),
            session: Rc::default(),
            closed: Rc::default(),
        };
        let mut context = WebContext::new(Some(data));
        let builder = WebViewBuilder::new_with_web_context(&mut context)
            .with_additional_browser_args(ENGINE_SWITCHES)
            // Costs nothing by itself, and has to be the same in every window of a profile.
            .with_browser_extensions_enabled(true);
        Ok((Self::fill(window, builder, proxy, common, place)?, saved))
    }

    /// Another window of the same program, with no tab yet. It does not take the keyboard.
    fn sibling(&self, target: &EventLoopWindowTarget<Posted>, place: Option<Place>) -> Result<Self> {
        let title = if self.common.private { &private_title() } else { "Moray" };
        let window = window_builder(title, None).with_focused(false);
        let window =
            if let Some(place) = place { put(window, target, place) } else { window }.build(target)?;
        if place.is_some_and(|place| place.maximised) {
            window.set_maximized(true); // tao undoes it when it shows a window without the focus
        }
        let builder = WebViewBuilder::new().with_environment(self.environment.clone());
        Self::fill(window, builder, self.proxy.to(next_window()), self.common.clone(), place)
    }

    fn fill(
        window: Window,
        builder: WebViewBuilder,
        proxy: Sender,
        common: Common,
        place: Option<Place>,
    ) -> Result<Self> {
        let ipc = proxy.clone();
        let loaded = Rc::new(Cell::new(false));
        let ui_loaded = loaded.clone();
        let ui = builder
            // Keeps the private session alive even while every tab is released.
            .with_incognito(common.private)
            .with_html(language::page())
            .with_ipc_handler(move |request| match serde_json::from_str(request.body()) {
                Ok(command) => post(&ipc, UserEvent::Ui(command)),
                Err(error) => eprintln!("bad UI message: {error}"),
            })
            // The strip holds the IPC channel, so after its own page it may load nothing,
            // not even something dropped on it.
            .with_navigation_handler(move |_| !loaded.replace(true))
            .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
            .with_focused(false) // the page or the address gets the keyboard
            .with_browser_accelerator_keys(false)
            .with_default_context_menus(cfg!(debug_assertions))
            .with_bounds(Rect {
                position: PhysicalPosition::new(0, 0).into(),
                size: PhysicalSize::new(1, 1).into(),
            })
            .build_as_child(&window)?;
        attach_shortcuts(&ui, &proxy, None)?;
        attach_crashes(&ui, &proxy)?;

        let browser = Self {
            views: HashMap::new(),
            environment: ui.environment(),
            ui,
            ui_loaded,
            speaks_english: language::is_english(),
            window,
            proxy,
            senders: HashMap::new(),
            common,
            tabs: Tabs::default(),
            shown: Vec::new(),
            front: None,
            split: None,
            palette: false,
            quick: None,
            fullscreen: false,
            bare: false,
            laid_out: (false, false),
            peek: false,
            minimised: false,
            maximised: false,
            place: Cell::new(place.unwrap_or_default()),
            picking: None,
            look: None,
            offer: None,
            suggested: None,
            suggested_frame: None,
            extra_bar: None,
            notice: String::new(),
            rows: 0,
            start: false,
            overview: false,
        };
        browser.apply_theme()?;
        Ok(browser)
    }

    /// The interface starts anew in the chosen language; it gets everything else when it is ready.
    fn apply_language(&mut self) -> Result<()> {
        language::set(self.common.settings.language);
        if self.speaks_english != language::is_english() {
            self.speaks_english = language::is_english();
            if self.common.private {
                self.window.set_title(&private_title());
            }
            self.notice.clear();
            self.load_ui()?;
        }
        Ok(())
    }

    fn load_ui(&self) -> Result<()> {
        self.ui_loaded.set(false);
        Ok(self.ui.load_html(&language::page())?)
    }

    /// Without the engine no window can even be closed. The tabs are saved at every change.
    fn start_again(&self) -> Result<()> {
        // Sooner, it would most likely crash again and again.
        if STARTED.get().is_none_or(|start| start.elapsed() < Duration::from_secs(10)) {
            message(
                None,
                &tr!(
                    "A böngésző motorja (WebView2) leállt, ezért a Moray most bezárul.",
                    "The engine of the browser (WebView2) has stopped, so Moray will close."
                ),
                MB_ICONERROR,
            );
            std::process::exit(1);
        }
        if let Some(lock) = &*self.common.session_lock {
            lock.unlock()?; // the next one takes the tabs over
        }
        let switches = std::env::args().skip(1).filter(|arg| arg.starts_with("--"));
        std::process::Command::new(std::env::current_exe()?).args(switches).spawn()?;
        std::process::exit(0);
    }

    /// Colours the tab strip and, through the shared profile, every page.
    fn apply_theme(&self) -> Result<()> {
        let (window, pages) = match self.common.settings.theme {
            Theme::Auto => (None, wry::Theme::Auto),
            Theme::Light => (Some(tao::window::Theme::Light), wry::Theme::Light),
            Theme::Dark => (Some(tao::window::Theme::Dark), wry::Theme::Dark),
        };
        self.window.set_theme(window);
        // `--face` of `ui/index.html`: what shows below the strip until a list that opens there is drawn.
        let face = match self.window.theme() {
            _ if self.common.private => (0x0c, 0x1f, 0x2b, 255),
            tao::window::Theme::Light => (0xee, 0xed, 0xf2, 255),
            _ => (0x0c, 0x0b, 0x11, 255),
        };
        self.ui.set_background_color(face)?;
        Ok(self.ui.set_theme(pages)?)
    }

    fn toggle_bar(&mut self, bar: ExtraBar) -> Result<()> {
        self.extra_bar = if self.extra_bar == Some(bar) { None } else { Some(bar) };
        self.offer = None;
        self.suggested = None;
        self.suggested_frame = None;
        self.stop_picking()?;
        self.layout()
    }

    fn toggle_page(&mut self, page: ExtraBar) -> Result<()> {
        if self.extra_bar == Some(page) {
            return self.show_active();
        }
        self.set_overview(false)?;
        self.toggle_bar(page)?;
        Ok(self.ui.focus()?)
    }

    /// Where it is now, or was before it was maximised or minimised.
    fn place(&self) -> Place {
        let maximised = self.window.is_maximized();
        let mut place = self.place.get();
        if !maximised
            && !self.fullscreen
            && !self.window.is_minimized()
            && let Ok(corner) = self.window.outer_position()
        {
            let size = self.window.inner_size();
            place = Place { x: corner.x, y: corner.y, width: size.width, height: size.height, maximised };
            self.place.set(place);
        }
        Place { maximised, ..place }
    }

    /// Brings back tabs of the last run. They load when first shown.
    fn restore_tabs(&mut self, mut tabs: Vec<SavedTab>) {
        let mut active = None;
        tabs.sort_by_key(|tab| !tab.pinned); // version 0.2.0 put all windows into one list
        for saved in tabs {
            let id = self.tabs.open();
            if let Some(tab) = self.tabs.get_mut(id) {
                (tab.url, tab.title, tab.rest) = (saved.url, saved.title, Rest::Released);
                (tab.pinned, tab.group, tab.icon) = (saved.pinned, saved.group, saved.icon);
            }
            active = if saved.active { Some(id) } else { active };
        }
        if let Some(id) = active.or(self.tabs.active().map(|tab| tab.id)) {
            self.tabs.activate(id); // also shows its group
        }
        self.note_session();
    }

    fn save_session(&self) -> Result<()> {
        self.note_session();
        self.write_session()
    }

    fn note_session(&self) {
        let active = self.tabs.active().map(|tab| tab.id);
        let open = self.tabs.iter().filter(|tab| tab.url != BLANK);
        let tabs: Vec<_> = open
            .map(|tab| SavedTab {
                url: tab.url.clone(),
                title: String::new(),
                active: Some(tab.id) == active,
                pinned: tab.pinned,
                group: tab.group.clone(),
                icon: tab.icon.clone(),
            })
            .collect();
        let window = SavedWindow { place: Some(self.place()), tabs };
        self.common.session.borrow_mut().windows.insert(self.number(), window);
    }

    fn write_session(&self) -> Result<()> {
        let mut session = self.common.session.borrow_mut();
        let front = session.windows.get(&session.front);
        let others =
            session.windows.iter().filter(|(number, _)| **number != session.front).map(|(_, window)| window);
        let mut windows: Vec<_> = front.into_iter().chain(others).cloned().collect();
        // Without any tab, one stays for its place.
        if windows.iter().any(|window| !window.tabs.is_empty()) {
            windows.retain(|window| !window.tabs.is_empty());
        } else {
            windows.truncate(1);
        }
        if self.common.session_lock.is_some() && windows != session.saved {
            self.common.store.save_session(&windows)?;
            session.saved = windows;
        }
        Ok(())
    }

    /// A window that is closed while others stay takes its tabs along, as if they were closed one by one.
    fn forget_session(&self) -> Result<()> {
        let tabs =
            self.tabs.iter().filter(|tab| tab.url != BLANK).map(|tab| (tab.url.clone(), tab.title.clone()));
        self.common.closed.borrow_mut().extend(tabs);
        self.common.session.borrow_mut().windows.remove(&self.number());
        self.write_session()
    }

    fn number(&self) -> u32 {
        self.proxy.window.load(Ordering::Relaxed)
    }

    /// Takes a tab out with its page, which goes on as if nothing had happened.
    fn give_away(&mut self, id: TabId) -> Result<Option<MovingTab>> {
        if self.picking == Some(id) {
            self.stop_picking()?;
        }
        let page = self.views.remove(&id).zip(self.senders.remove(&id));
        let tab = self.tabs.close(id);
        self.shown.retain(|shown| *shown != id);
        self.sync()?;
        Ok(tab.map(|tab| (tab, page)))
    }

    fn take_in(&mut self, (mut tab, page): MovingTab) -> Result<()> {
        let id = tab.id;
        tab.hidden_since = Some(Instant::now()); // until it is shown below
        if let Some((view, sender)) = page {
            view.reparent(self.window.hwnd())?;
            sender.window.store(self.number(), Ordering::Relaxed);
            self.views.insert(id, view);
            self.senders.insert(id, sender);
        }
        self.tabs.take_in(tab);
        self.send_icon(self.tabs.get(id).expect("just added"))?;
        self.set_overview(false)?;
        self.layout()?;
        self.sync()?;
        self.notify_moved()
    }

    fn open_tab(&mut self, url: &str) -> Result<()> {
        let id = self.tabs.open();
        if let Some(tab) = self.tabs.get_mut(id) {
            url.clone_into(&mut tab.url);
        }
        let view = match self.build_view(id, url) {
            Ok(view) => view,
            Err(error) => {
                self.tabs.close(id);
                return Err(error);
            }
        };
        self.views.insert(id, view);
        self.set_overview(false)?;
        self.sync()?;
        if url == BLANK { self.focus_address() } else { self.focus_page() }
    }

    fn build_view(&mut self, id: TabId, url: &str) -> Result<WebView> {
        let sender = self.proxy.to(self.number());
        let (title, load) = (sender.clone(), sender.clone());
        let main_url = Rc::new(RefCell::new(String::new()));
        let navigating = main_url.clone();
        let no_sale = self.common.settings.no_sale;
        // Nothing is offered in a private window.
        let offer_script = if self.common.private {
            String::new()
        } else {
            include_str!("../ui/offer.js")
                .replace("KEY", &format!("'{}'", frame_key()))
                .replace("LOGIN", include_str!("../ui/login.js").trim_end())
        };
        let view = WebViewBuilder::new()
            .with_navigation_handler(move |url| {
                let allowed = !address::is_network_file(&url); // a local page can link to one
                if allowed {
                    *navigating.borrow_mut() = url;
                }
                allowed
            })
            .with_environment(self.environment.clone())
            .with_incognito(self.common.private)
            .with_initialization_script(include_str!("../ui/typed.js"))
            .with_initialization_script(include_str!("../ui/names.js"))
            .with_initialization_script(include_str!("../ui/media.js"))
            .with_initialization_script_for_main_only(offer_script, false)
            .with_initialization_script(if no_sale { NO_SALE } else { "" })
            .with_initialization_script_for_main_only(
                if self.common.settings.pull_refresh { include_str!("../ui/pull.js") } else { "" },
                true,
            )
            .with_visible(false)
            .with_focused(false)
            .with_hotkeys_zoom(true)
            .with_bounds(self.page_bounds())
            .with_document_title_changed_handler(move |text| post(&title, UserEvent::Title(id, text)))
            .with_on_page_load_handler(move |event, _| {
                post(&load, UserEvent::Loading(id, matches!(event, PageLoadEvent::Started)));
            })
            .build_as_child(&self.window)?;
        attach_shortcuts(&view, &sender, Some(id))?;
        attach_page_events(&view, id, &sender)?;
        attach_page_names(&view, id, &sender)?;
        if !self.common.private {
            attach_login_frames(&view, id, &sender, &self.common.login_frame)?;
        }
        attach_zoom(&view, id, &sender)?;
        attach_icon_and_sound(&view, id, &sender)?;
        if self.tabs.get(id).is_some_and(|tab| tab.muted) {
            set_muted(&view, true)?;
        }
        attach_new_windows(&view, &sender)?;
        if !self.common.private && !self.common.app {
            attach_marks(&view, id, &sender)?;
        }
        let ask = self.common.ask_where.clone();
        downloads::attach(&view, id, self.common.downloads.clone(), sender.clone(), move || ask.get())?;
        attach_blocker(
            &view,
            id,
            self.common.blocker.clone(),
            self.common.report.clone(),
            main_url,
            no_sale,
        )?;
        self.common.youtube_scripts.borrow_mut().remove(&id); // of an earlier view of this tab
        self.set_youtube_script(id, &view)?;
        self.apply_zoom(&view, url)?;
        if self.common.settings.dark_pages {
            self.darken(&view, url)?;
        }
        view.load_url(url)?; // last, so the blocker sees the very first request
        self.senders.insert(id, sender);
        Ok(view)
    }

    /// Returns `false` once the last tab is gone and the browser should exit.
    fn handle(&mut self, event: UserEvent) -> Result<bool> {
        let Some(event) = self.note_quick(event)? else { return Ok(true) };
        match event {
            // `carry.rs` keeps these to itself: they need all windows.
            UserEvent::Ui(
                UiCommand::CarryTab { .. }
                | UiCommand::PutTabDown
                | UiCommand::Quit
                | UiCommand::TabMenu { .. },
            ) => {}
            // These need the tabs or the address bar.
            UserEvent::Shortcut(
                Shortcut::NewTab
                | Shortcut::ReopenTab
                | Shortcut::Overview
                | Shortcut::FocusAddress
                | Shortcut::History
                | Shortcut::Bookmarks
                | Shortcut::Downloads
                | Shortcut::Palette
                | Shortcut::Settings,
            ) if self.common.app => return Ok(true),
            UserEvent::OpenTab(url) if self.common.app => {
                if store::is_web(&url) {
                    std::process::Command::new(std::env::current_exe()?).arg(url).spawn()?;
                }
            }
            UserEvent::OpenTab(url) => self.open_tab(&url)?,
            UserEvent::OpenLink(link) => {
                self.window.set_minimized(false);
                self.window.set_focus();
                if let Some(url) = address::resolve(&link, self.common.settings.search) {
                    self.open_tab(&url)?;
                }
            }
            UserEvent::Title(id, title) => {
                if let Some(tab) = self.tabs.get_mut(id) {
                    if !self.common.private {
                        log(self.common.store.set_title(&tab.url, &title));
                    }
                    tab.title = title;
                }
            }
            UserEvent::Loading(id, loading) => {
                if let Some(tab) = self.tabs.get_mut(id) {
                    tab.loading = loading;
                }
                if loading {
                    if self.picking == Some(id) {
                        self.picking = None; // `picker.js` went with the old page
                    }
                    self.hide_ads(id)?;
                    let scroll = self.tabs.get_mut(id).map(|tab| std::mem::take(&mut tab.scroll));
                    if let (Some(scroll), Some(view)) =
                        (scroll.filter(|scroll| *scroll > 0.0), self.views.get(&id))
                    {
                        view.evaluate_script(&format!("({})({scroll})", include_str!("../ui/scroll.js")))?;
                    }
                } else {
                    self.draw_marks(id, false)?;
                }
            }
            UserEvent::Fullscreen(id, fullscreen) => {
                if let Some(tab) = self.tabs.get_mut(id) {
                    tab.fullscreen = fullscreen;
                }
            }
            UserEvent::Ui(UiCommand::Passwords(command)) => {
                self.notice = self
                    .password_command(command)
                    .unwrap_or_else(|error| tr!("Hiba: {error}", "Error: {error}"));
            }
            UserEvent::Ui(UiCommand::Offer { answer }) => self.answer_offer(answer)?,
            UserEvent::LoginRead(url, found) => {
                self.notice = self
                    .save_login(url, &found)
                    .unwrap_or_else(|error| tr!("Hiba: {error}", "Error: {error}"));
            }
            UserEvent::Filters(engine) => self.common.blocker.set_engine(engine),
            UserEvent::Rest(id, typed, scroll) => self.suspend(id, typed, scroll)?,
            UserEvent::Asleep(id, asleep) => {
                if let Some(tab) = self.tabs.get_mut(id)
                    && tab.hidden_since.is_some()
                    && asleep
                {
                    tab.rest = Rest::Asleep;
                }
            }
            UserEvent::Memory(processes) => self.show_memory(&processes)?,
            UserEvent::Free(id, typed, scroll) => {
                if self.tabs.get(id).is_some_and(|tab| tab.hidden_since.is_none()) {
                    return Ok(true); // shown again in the meantime
                }
                if typed {
                    self.suspend(id, true, scroll)?
                } else {
                    if let Some(tab) = self.tabs.get_mut(id) {
                        tab.scroll = scroll;
                    }
                    self.release(id)
                }
                self.measure_memory()?;
            }
            UserEvent::NoArticle => {
                self.inform(&tr!(
                    "Ezen az oldalon nem találtam cikket, ezért nincs mit olvasó nézetben mutatni.",
                    "There is no article on this page, so there is nothing to show in the reading view."
                ));
            }
            UserEvent::ReaderLook(id, look, left) => {
                if let Some(reader) = look
                    && reader != self.common.settings.reader
                {
                    self.change_settings(Settings { reader, ..self.common.settings })?;
                }
                // Moray asks, and the page answers once the user has changed something.
                if let Some(view) = self.views.get(&id).filter(|_| left > 0) {
                    let proxy = self.proxy.clone();
                    ask_page(&view.webview(), "window.__morayReader?.look()", move |said| {
                        if let Some(look) = said.and_then(Reader::from_page) {
                            post(&proxy, UserEvent::ReaderLook(id, Some(look), left - 1));
                        }
                    })?;
                }
                return Ok(true);
            }
            UserEvent::NoVideo => {
                self.inform(&tr!("Ezen az oldalon nem találtam olyan videót, amit külön ablakba tehetek. Ha van rajta, előbb indítsd el.", "There is no video on this page that can go into its own window. If there is one, start it first."));
            }
            UserEvent::WholePage(title, picture) => self.save_picture(&title, picture),
            UserEvent::Ui(UiCommand::PictureInPicture) => {
                if let Some(view) = self.active_view() {
                    let proxy = self.proxy.clone();
                    ask_page(&view.webview(), include_str!("../ui/pip.js"), move |done| {
                        if done != Some(true.into()) {
                            post(&proxy, UserEvent::NoVideo);
                        }
                    })?;
                }
            }
            UserEvent::Ui(UiCommand::ToggleApp) => self.toggle_app()?,
            UserEvent::Ui(UiCommand::ToggleSplit) | UserEvent::Shortcut(Shortcut::Split) => {
                if self.shown.len() == 2 {
                    self.split = None;
                } else if let Some(id) = self.tabs.active().map(|tab| tab.id) {
                    self.split_with(id);
                }
            }
            UserEvent::OpenQuick(url) if self.common.app => return self.handle(UserEvent::OpenTab(url)),
            UserEvent::OpenQuick(url) => self.open_quick(&url)?,
            UserEvent::Escape(id) => {
                if self.quick.as_ref().is_none_or(|tab| tab.id != id) {
                    return Ok(true);
                }
                self.close_quick()?;
            }
            UserEvent::Ui(UiCommand::Quick { keep: false }) => self.close_quick()?,
            UserEvent::Ui(UiCommand::Quick { keep: true }) => {
                if let Some(tab) = self.quick.take() {
                    shape(&self.ui, &[])?;
                    let id = self.tabs.insert(tab);
                    self.send_icon(self.tabs.get(id).expect("just added"))?;
                    self.layout()?;
                    self.show_active()?;
                }
            }
            UserEvent::Ui(UiCommand::QuickBox(area)) => {
                if let Some(view) = self.quick.as_ref().and_then(|tab| self.views.get(&tab.id)) {
                    let inside = Area {
                        x: area.x + 1.0,
                        y: area.y + QUICK_HEAD,
                        width: area.width - 2.0,
                        height: area.height - QUICK_HEAD - 1.0,
                    };
                    self.cut_out(Some(area))?;
                    view.set_bounds(Rect {
                        position: PhysicalPosition::new(self.scaled(inside.x), self.scaled(inside.y)).into(),
                        size: PhysicalSize::new(self.scaled(inside.width), self.scaled(inside.height)).into(),
                    })?;
                    view.set_visible(true)?;
                    raise(view)?;
                }
                return Ok(true);
            }
            UserEvent::DoubleCtrl => {
                if self.common.settings.double_ctrl && !self.common.app {
                    self.open_palette(!self.palette)?;
                }
            }
            UserEvent::Shortcut(Shortcut::Palette) => self.open_palette(!self.palette)?,
            UserEvent::Ui(UiCommand::Palette { open }) => self.open_palette(open)?,
            UserEvent::Ui(UiCommand::PaletteBox(area)) => {
                if self.palette {
                    self.cut_out(Some(area))?;
                }
                return Ok(true);
            }
            UserEvent::Ui(UiCommand::PaletteFind { text }) => {
                let mut pages = self.common.store.find(&text)?;
                pages.truncate(PALETTE_PAGES);
                let answer = serde_json::to_string(&(text, pages))?;
                self.ui.evaluate_script(&format!("window.showPalette?.(...{answer})"))?;
                return Ok(true);
            }
            UserEvent::Ui(UiCommand::MuteAll { on }) => {
                let others: Vec<_> =
                    self.tabs.iter().filter(|tab| tab.muted != on).map(|tab| tab.id).collect();
                others.into_iter().try_for_each(|id| self.toggle_mute(id))?;
            }
            UserEvent::Ui(UiCommand::ToggleBare) | UserEvent::Shortcut(Shortcut::Bare) => {
                (self.bare, self.peek) = (!self.bare, false);
            }
            UserEvent::Ui(UiCommand::Peek { on }) => {
                self.peek = on && self.bare;
                self.layout()?;
                return Ok(true);
            }
            UserEvent::Ui(UiCommand::SplitAt { share }) => {
                if let Some(split) = &mut self.split {
                    split.share = share.clamp(0.2, 0.8);
                }
                self.place_pages()?;
                return Ok(true);
            }
            UserEvent::Focused(id) => {
                if self.shown.len() < 2 || !self.shown.contains(&id) || self.front == Some(id) {
                    return Ok(true);
                }
                self.tabs.activate(id);
            }
            UserEvent::AppFound(page, icon, found) => self.draw_app_icon(&page, icon.as_deref(), &found)?,
            UserEvent::Ui(UiCommand::AddApp { name, url, icon }) => self.add_app(&name, &url, &icon),
            UserEvent::Ui(UiCommand::SaveWholePage) => {
                if let (Some(view), Some(tab)) = (self.active_view(), self.tabs.active()) {
                    let (proxy, title) = (self.proxy.clone(), tab.title.clone());
                    take_whole_page(view, move |picture| post(&proxy, UserEvent::WholePage(title, picture)))?;
                }
            }
            UserEvent::Update(version) => self.common.update = Some(version),
            UserEvent::Ui(UiCommand::ShowUpdate) => self.update()?,
            UserEvent::Updated(_) => {
                self.common.updating = false;
                self.inform(&tr!(
                    "A frissítés nem sikerült: nem tudtam letölteni, vagy nem ment át az ellenőrzésen.\n\n\
                     Semmi sem változott. Próbáld meg később.",
                    "The update failed: it could not be downloaded, or it did not pass the check.\n\n\
                     Nothing has changed. Try again later."
                ));
            }
            UserEvent::Ui(UiCommand::ToggleMemory) => {
                self.toggle_bar(ExtraBar::Memory)?;
                self.measure_memory()?;
            }
            UserEvent::Ui(UiCommand::MeasureMemory) => {
                self.measure_memory()?;
                return Ok(true);
            }
            UserEvent::Ui(UiCommand::FreeTab { id }) => self.free_tab(id)?,
            UserEvent::Ui(UiCommand::ToggleHiding) => {
                self.toggle_bar(ExtraBar::Hiding)?;
                if self.extra_bar == Some(ExtraBar::Hiding) {
                    self.pick_element()?;
                }
            }
            UserEvent::Ui(UiCommand::ToggleWatch) if !self.common.private && !self.common.app => {
                self.toggle_bar(ExtraBar::Watch)?;
                if self.extra_bar == Some(ExtraBar::Watch) {
                    self.pick_element()?;
                }
            }
            UserEvent::Ui(UiCommand::ToggleWatch) => {}
            UserEvent::Ui(UiCommand::WatchPage) => {
                self.stop_picking()?;
                self.watch("")?;
            }
            UserEvent::Ui(UiCommand::Unwatch { id }) => {
                self.common.store.unwatch(id)?;
                self.look.take_if(|look| look.id == id);
            }
            UserEvent::Ui(UiCommand::Calm { id }) => {
                self.common.store.calm(id)?;
                let more = self.common.store.watched()?.iter().any(|watch| watch.old.is_some());
                if self.extra_bar == Some(ExtraBar::Changed) && !more {
                    self.toggle_bar(ExtraBar::Changed)?;
                }
            }
            UserEvent::WatchLoaded(id) => {
                if let Some(look) = self.look.as_ref().filter(|look| look.id == id) {
                    let (part, site) =
                        (serde_json::to_string(&look.part)?, serde_json::to_string(&look.site)?);
                    let script = format!("{}({part}, {site})", include_str!("../ui/watch.js").trim_end());
                    let proxy = self.proxy.clone();
                    // Without an answer the page went on to another, which will load in its turn.
                    ask_page(&look.view.webview(), &script, move |said| {
                        if let Some(said) = said {
                            post(&proxy, UserEvent::Watched(id, said.as_str().map(str::to_owned)));
                        }
                    })?;
                }
                return Ok(true);
            }
            UserEvent::Watched(id, text) => {
                if self.look.take_if(|look| look.id == id).is_none() {
                    return Ok(true);
                }
                let changed = self.common.store.looked(id, text.as_deref())?;
                // Nothing the user is busy with gives way; the start page tells of it too.
                if changed && self.extra_bar.is_none() {
                    self.toggle_bar(ExtraBar::Changed)?;
                }
                if changed {
                    self.window.request_user_attention(Some(UserAttentionType::Informational));
                }
                self.look_at_pages()?;
            }
            UserEvent::Ui(UiCommand::PickElement) => self.pick_element()?,
            UserEvent::Ui(UiCommand::RestoreHidden { all }) => {
                if let Some(view) = self.active_view() {
                    let page = view.url()?;
                    self.common.hidden.borrow_mut().restore(&page, all)?;
                    self.apply_hidden(&page)?;
                }
            }
            UserEvent::Ui(UiCommand::Menu { right, bottom }) => self.main_menu(right, bottom)?,
            UserEvent::Ui(UiCommand::Print) | UserEvent::Shortcut(Shortcut::Print) => {
                // Not a page that lies unseen below one of ours.
                let hidden = self.start || self.overview || self.extra_bar.is_some_and(ExtraBar::is_page);
                let quick = self.quick.as_ref().and_then(|tab| self.views.get(&tab.id));
                if let Some(view) = quick.or(self.active_view()).filter(|_| !hidden) {
                    view.focus()?;
                    let webview = view.webview().cast::<ICoreWebView2_16>()?;
                    // SAFETY: `view` is alive and we are on its thread.
                    unsafe { webview.ShowPrintUI(COREWEBVIEW2_PRINT_DIALOG_KIND_BROWSER)? };
                }
            }
            UserEvent::Ui(UiCommand::ToggleReader) | UserEvent::Shortcut(Shortcut::Reader) => {
                if let Some(view) = self.active_view() {
                    let proxy = self.proxy.clone();
                    let reader = include_str!("../ui/reader.js")
                        .replace("LOOK", &serde_json::to_string(&self.common.settings.reader)?)
                        .replace("TEXTS", &reader_texts()?);
                    let id = self.tabs.active().map(|tab| tab.id);
                    view.evaluate_script_with_callback(&reader, move |found| {
                        if found == "false" {
                            post(&proxy, UserEvent::NoArticle);
                        } else if let Some(id) = id {
                            post(&proxy, UserEvent::ReaderLook(id, None, READER_ANSWERS));
                        }
                    })?;
                    view.focus()?;
                }
            }
            // Any page could send this while the user picks, but it only ever changes that page's site.
            UserEvent::PageNames(id, source, text) if text.starts_with('{') => {
                self.offer_login(id, &source, &text, None)?;
            }
            UserEvent::FrameLogin(id, source, text) => {
                let frame = self.common.login_frame.take().filter(|frame| frame.page == source);
                self.offer_login(id, &source, &text, frame)?;
            }
            UserEvent::Zoomed(id, page, zoom) => {
                if let (Some(tab), Some(view)) = (self.tabs.get(id), self.views.get(&id))
                    && tab.url == page
                    && !same_zoom(self.common.sites.borrow().zoom(&page), zoom)
                {
                    // On a new page the engine goes back to the last size that we changed, and
                    // reports it like a choice of the user. Nobody zooms that soon.
                    if tab.arrived.is_some_and(|at| at.elapsed() < Duration::from_millis(100)) {
                        self.apply_zoom(view, &page)?;
                    } else if same_zoom(zoom_of(view)?, zoom) {
                        self.common.sites.borrow_mut().set_zoom(&page, zoom)?;
                        self.apply_zooms(Some(id))?;
                    }
                }
            }
            UserEvent::PageNames(id, _, text) if self.picking == Some(id) && text.starts_with('"') => {
                self.picking = None;
                let part: String = serde_json::from_str(&text)?;
                if self.extra_bar == Some(ExtraBar::Watch) {
                    if part.is_empty() { self.toggle_bar(ExtraBar::Watch)? } else { self.watch(&part)? }
                } else if let Some(view) = self.views.get(&id) {
                    let page = view.url()?;
                    self.common.hidden.borrow_mut().add(&page, part)?;
                    self.apply_hidden(&page)?;
                }
            }
            UserEvent::PageNames(id, _, text) if !text.starts_with("[[") => {
                if let (Some(tab), Ok(colour)) =
                    (self.tabs.get_mut(id), serde_json::from_str::<Vec<u8>>(&text))
                {
                    tab.colour = colour.try_into().ok().filter(is_colourful);
                }
            }
            UserEvent::PageNames(id, _, names) => {
                // A page can send anything here, but the answer is only ever CSS for that page.
                if let (Some(view), Ok((classes, ids))) =
                    (self.views.get(&id), serde_json::from_str::<(Vec<String>, Vec<String>)>(&names))
                {
                    add_css(view, &self.common.blocker.names_css(&view.url()?, &classes, &ids))?;
                }
            }
            UserEvent::Ui(UiCommand::ToggleBlocking) => {
                if let Some(view) = self.active_view() {
                    self.common.blocker.toggle(&view.url()?)?;
                    self.set_youtube_scripts()?;
                    view.reload()?;
                }
            }
            UserEvent::Ui(UiCommand::ToggleShield) => self.toggle_bar(ExtraBar::Shield)?,
            UserEvent::Ui(UiCommand::ToggleDownloads) | UserEvent::Shortcut(Shortcut::Downloads) => {
                self.toggle_bar(ExtraBar::Downloads)?;
            }
            UserEvent::DownloadStarted(id) => {
                // A link that opened a tab only for a file leaves nothing to see there.
                let empty = self.views.get(&id).is_some_and(|view| view.url().is_ok_and(|url| url == BLANK));
                let order: Vec<_> = self.tabs.iter().map(|tab| tab.id).collect();
                let place = order.iter().position(|other| *other == id).unwrap_or_default();
                if empty && place > 0 && self.tabs.get(id).is_some_and(|tab| tab.url != BLANK) {
                    if self.tabs.active().is_some_and(|tab| tab.id == id) {
                        self.tabs.activate(order[place - 1]); // the page with the link
                    }
                    self.close_tabs(&[id])?;
                    self.common.closed.borrow_mut().pop();
                }
            }
            UserEvent::DownloadChanged | UserEvent::Ui(UiCommand::RefreshDownloads) => {
                self.show_downloads()?;
                return Ok(true);
            }
            UserEvent::AskWhere(id) => {
                let place = self.common.downloads.borrow().proposed(id);
                if let Some(place) = place {
                    let place = self.pick_file(Some(&place.to_string_lossy()), ANY_FILE);
                    self.common.downloads.borrow_mut().answer(id, place.as_deref())?;
                }
            }
            UserEvent::Ui(UiCommand::Download { id, action }) => {
                // Windows may let other events in while it opens something, so nothing is borrowed then.
                let file = self.common.downloads.borrow().finished(id);
                let done = match (action, file) {
                    (downloads::Action::Open, Some(file)) => downloads::open(&file, self.hwnd()),
                    (downloads::Action::Show, Some(file)) => downloads::show_in_folder(&file),
                    _ => self.common.downloads.borrow_mut().act(id, action),
                };
                if let Err(error) = done {
                    self.inform(&error.to_string());
                }
            }
            UserEvent::Ui(UiCommand::ClearDownloads) => {
                self.common.downloads.borrow_mut().clear();
                if self.common.downloads.borrow().len() == 0 {
                    self.extra_bar = None;
                }
                self.layout()?;
            }
            UserEvent::Ui(UiCommand::ChooseFolder) => downloads::choose_folder(&self.ui, self.hwnd())?,
            UserEvent::Ui(UiCommand::RefreshShield) => self.layout()?,
            UserEvent::Crashed { all: false } => self.load_ui()?,
            UserEvent::Crashed { all: true } => self.start_again()?,
            UserEvent::Ui(UiCommand::Ready) => {
                for tab in self.tabs.iter() {
                    self.send_icon(tab)?;
                }
                self.send_background()?;
                self.send_keys("")?;
                self.show_downloads()?;
            }
            UserEvent::Icon(id, page, icon) => {
                if let Some(tab) = self.tabs.get_mut(id) {
                    tab.icon = icon.map(Rc::from);
                    let unsure = std::mem::take(&mut tab.icon_unsure);
                    if (tab.icon.is_some() || unsure) && !self.common.private {
                        log(self.common.store.set_icon(&page, tab.icon.as_deref()));
                    }
                    self.send_icon(self.tabs.get(id).expect("found above"))?;
                }
            }
            UserEvent::Playing(id, playing) => {
                if let Some(tab) = self.tabs.get_mut(id) {
                    tab.set_playing(playing);
                }
                if self.extra_bar == Some(ExtraBar::Media) {
                    self.ask_media(id, "")?;
                    self.layout()?;
                }
            }
            UserEvent::Media(id, said) => {
                // From the page, so it is only shown, never trusted.
                if let (Some(tab), Ok(media)) = (self.tabs.get_mut(id), serde_json::from_str(&said)) {
                    tab.media = media;
                }
            }
            UserEvent::Ui(UiCommand::ToggleMedia) => {
                let playing: Vec<_> =
                    self.tabs.iter().filter(|tab| tab.has_media()).map(|tab| tab.id).collect();
                for id in playing {
                    self.ask_media(id, "")?;
                }
                self.toggle_bar(ExtraBar::Media)?;
            }
            UserEvent::Ui(UiCommand::Media { id, action }) => {
                let Some(tab) = self.tabs.get_mut(id) else { return Ok(true) };
                let what = match action {
                    MediaAction::Play => "play",
                    MediaAction::Pause => "pause",
                    MediaAction::Next => "nexttrack",
                    MediaAction::Previous => "previoustrack",
                };
                tab.held = Some(matches!(action, MediaAction::Pause));
                if let (Rest::Asleep, Some(view)) = (tab.rest, self.views.get(&id)) {
                    // SAFETY: `view` is alive and we are on its thread.
                    unsafe { view.webview().cast::<ICoreWebView2_3>()?.Resume()? };
                    (tab.rest, tab.hidden_since) = (Rest::Awake, Some(Instant::now()));
                }
                self.ask_media(id, what)?;
            }
            UserEvent::Ui(UiCommand::MoveTab { id, index }) => self.tabs.move_to(id, index),
            UserEvent::Ui(UiCommand::ToggleMute { id }) => self.toggle_mute(id)?,
            UserEvent::Tab(id, action) => self.act_on_tab(id, action)?,
            UserEvent::MenuClosed => self.ui.focus()?,
            UserEvent::SourceChanged(id, new_page) => {
                if new_page && self.suggested == Some(id) {
                    self.end_suggestion()?;
                }
                let mut darken = false;
                if let (Some(view), Some(tab)) = (self.views.get(&id), self.tabs.get_mut(id)) {
                    let url = view.url()?;
                    if block::host(&url) != block::host(&tab.url) {
                        darken = self.common.settings.dark_pages;
                        tab.colour = None; // the next page of the same site most likely has the same
                    }
                    tab.url = url;
                    if new_page {
                        tab.icon_unsure = false;
                        tab.held = None;
                        tab.media = Media::default();
                        tab.arrived = Some(Instant::now());
                    }
                    if !self.common.private {
                        log(self.common.store.visit(&tab.url));
                    }
                    self.apply_zoom(view, &view.url()?)?;
                    if darken {
                        self.darken(view, &view.url()?)?;
                    }
                }
                if !new_page {
                    self.draw_marks(id, false)?;
                }
            }
            UserEvent::Ui(UiCommand::ToggleBookmark) | UserEvent::Shortcut(Shortcut::Bookmark) => {
                let active = self.tabs.active().map(|tab| tab.id);
                if let Some(tab) = active.and_then(|id| self.tabs.get_mut(id))
                    && tab.url != BLANK
                {
                    self.common.store.toggle_bookmark(&tab.url, &tab.title)?;
                    if let Some(icon) = &tab.icon {
                        self.common.store.set_icon(&tab.url, Some(icon))?;
                        tab.icon_unsure = true;
                    }
                }
            }
            UserEvent::Ui(UiCommand::Find) => self.find_in_page()?,
            UserEvent::Ui(UiCommand::Suggest { text }) => self.suggest(&text)?,
            UserEvent::Ui(UiCommand::CloseSuggestions) => {
                self.rows = 0;
                self.layout()?;
            }
            UserEvent::Ui(UiCommand::ToggleOverview) | UserEvent::Shortcut(Shortcut::Overview) => {
                self.set_overview(!self.overview)?;
                if self.overview { self.ui.focus()? } else { self.focus_page()? }
            }
            UserEvent::Ui(UiCommand::NewGroup { name, id }) => {
                let name = group_name(&name);
                if name.is_empty() {
                    return Ok(true);
                }
                if let Some(id) = id {
                    self.tabs.set_group(id, &name);
                    self.tabs.activate(id);
                    self.show_active()?;
                } else {
                    self.tabs.enter_group(&name);
                    self.open_tab(BLANK)?;
                }
            }
            UserEvent::Ui(UiCommand::RenameGroup { from, to }) => {
                self.tabs.rename_group(&from, &group_name(&to));
            }
            UserEvent::Shot(id, shot) => {
                if !self.shown.contains(&id)
                    && let Some(view) = self.views.get(&id)
                {
                    view.set_visible(false)?; // it stayed until the picture was taken
                }
                let message = serde_json::to_string(&(id, shot))?;
                self.ui.evaluate_script(&format!("window.setShot?.(...{message})"))?;
                return Ok(true);
            }
            UserEvent::Ui(UiCommand::SaveLater { id }) => self.save_later(id)?,
            UserEvent::Ui(UiCommand::RemoveLater { url }) => self.common.store.remove_later(&url)?,
            UserEvent::Ui(UiCommand::Forget { url, text }) => {
                self.common.store.forget(&url)?;
                self.common.closed.borrow_mut().retain(|(closed, _)| *closed != url);
                self.suggest(&text)?;
            }
            UserEvent::Ui(UiCommand::ImportBookmarks) => {
                let failed = |error| {
                    Some(tr!(
                        "Nem tudtam átvenni a Chrome könyvjelzőit.\n\n{error}",
                        "The bookmarks of Chrome could not be imported.\n\n{error}"
                    ))
                };
                if let Some(text) = self.import_bookmarks().unwrap_or_else(failed) {
                    self.send_bookmarks()?;
                    self.inform(&text);
                }
            }
            UserEvent::Ui(UiCommand::DefaultBrowser) => {
                let question = tr!(
                    "Felveszem a Moray böngészőt a Windows böngészőlistájára, és megnyitom a Windows beállításait. \
                     Ott neked kell kiválasztanod alapértelmezettnek.\n\nFolytatod?",
                    "Moray will be added to the browsers that Windows knows, and the settings of Windows will open. \
                     There you choose it as the default yourself.\n\nContinue?"
                );
                if self.confirm(&question) {
                    default_browser::register(&std::env::current_exe()?)?;
                    std::process::Command::new("explorer").arg(default_browser::SETTINGS).spawn()?;
                }
            }
            UserEvent::Ui(UiCommand::ToggleSettings) | UserEvent::Shortcut(Shortcut::Settings) => {
                keys::catch(None);
                self.notice.clear();
                self.toggle_page(ExtraBar::Settings)?;
            }
            UserEvent::Ui(UiCommand::ToggleHistory) | UserEvent::Shortcut(Shortcut::History) => {
                self.toggle_page(ExtraBar::History)?;
            }
            UserEvent::Ui(UiCommand::ToggleBookmarks) | UserEvent::Shortcut(Shortcut::Bookmarks) => {
                self.toggle_page(ExtraBar::Bookmarks)?;
            }
            UserEvent::Ui(UiCommand::Mark { note }) => {
                if let Some(id) = self.tabs.active().map(|tab| tab.id) {
                    self.mark(id, note)?;
                }
            }
            UserEvent::Mark(id, note) => self.mark(id, note)?,
            UserEvent::Marked(id, url, note, passage) => {
                let quick = self.quick.as_ref().filter(|tab| tab.id == id);
                let title = quick.or(self.tabs.get(id)).map_or("", |tab| &tab.title);
                let number = self.common.store.mark(&url, title, &passage)?;
                self.draw_marks(id, false)?;
                if note {
                    self.toggle_page(ExtraBar::Marks)?;
                    self.sync()?;
                    self.ui.evaluate_script(&format!("window.editNote?.({number})"))?;
                }
            }
            UserEvent::Ui(UiCommand::ToggleMarks) => self.toggle_page(ExtraBar::Marks)?,
            UserEvent::Ui(UiCommand::Marks) => {
                let list = serde_json::to_string(&self.common.store.marks()?)?;
                self.ui.evaluate_script(&format!("window.showMarks?.({list})"))?;
                return Ok(true);
            }
            UserEvent::Ui(UiCommand::Note { id, text }) => {
                self.common.store.set_note(id, &text)?;
                return Ok(true);
            }
            UserEvent::Ui(UiCommand::Unmark { id }) => {
                let page = self.common.store.page_of_mark(id)?.unwrap_or_default();
                self.common.store.unmark(id)?;
                self.redraw_marks(&page)?;
                return Ok(true);
            }
            UserEvent::Ui(UiCommand::History { text, limit }) => {
                let list = serde_json::to_string(&self.common.store.history(&text, limit)?)?;
                self.ui.evaluate_script(&format!("window.showHistory?.({list})"))?;
                return Ok(true);
            }
            UserEvent::Ui(UiCommand::ForgetVisit { url }) => {
                self.common.store.forget_visit(&url)?;
                self.common.closed.borrow_mut().retain(|(closed, _)| *closed != url);
            }
            UserEvent::Ui(UiCommand::OpenTab { url }) => {
                if store::is_web(&url) {
                    self.open_tab(&url)?;
                }
            }
            UserEvent::Ui(UiCommand::Bookmarks(command)) => self.change_bookmarks(command)?,
            UserEvent::Ui(UiCommand::Extensions(command)) => self.change_extensions(command)?,
            UserEvent::Unpacked(package) => self.add_extension(package)?,
            UserEvent::ExtensionAdded(result) => {
                if let Err(error) = result {
                    self.inform(&tr!(
                        "A motor nem fogadta el a bővítményt.\n\n{error}",
                        "The engine did not take the extension.\n\n{error}"
                    ));
                }
                self.list_extensions()?;
            }
            UserEvent::ExtensionsChanged => self.list_extensions()?,
            UserEvent::Ui(UiCommand::Permissions) | UserEvent::PermissionsChanged => {
                let proxy = self.proxy.clone();
                permissions::list(&self.ui.webview(), move |list| {
                    post(&proxy, UserEvent::Permissions(list));
                })?;
            }
            UserEvent::Permissions(list) => {
                let list = serde_json::to_string(&list)?;
                self.ui.evaluate_script(&format!("window.showPermissions?.({list})"))?;
                return Ok(true);
            }
            UserEvent::Ui(UiCommand::ForgetPermission { site, kind }) => {
                let proxy = self.proxy.clone();
                permissions::forget(&self.ui.webview(), &site, kind, move || {
                    post(&proxy, UserEvent::PermissionsChanged);
                })?;
            }
            UserEvent::Ui(UiCommand::ToggleLight) => {
                if let Some(view) = self.active_view() {
                    self.common.sites.borrow_mut().toggle_light(&view.url()?)?;
                    self.darken_all()?;
                }
            }
            UserEvent::Extensions(list) => {
                let list = serde_json::to_string(&list)?;
                self.ui.evaluate_script(&format!("window.showExtensions?.({list})"))?;
                return Ok(true);
            }
            // Other open windows take the change over when they next start.
            UserEvent::Ui(UiCommand::ToggleSide) => {
                let settings = self.common.settings;
                self.change_settings(Settings { wide_side: !settings.wide_side, ..settings })?;
            }
            UserEvent::Ui(UiCommand::ToggleSaver) => {
                let settings = self.common.settings;
                self.change_settings(Settings { saver: !settings.saver, ..settings })?;
            }
            UserEvent::Ui(UiCommand::Settings(settings)) => {
                self.change_settings(Settings {
                    start: self.common.settings.start,
                    reader: self.common.settings.reader,
                    wide_side: self.common.settings.wide_side,
                    ..settings
                })?;
            }
            UserEvent::Ui(UiCommand::CatchKey { action }) => {
                keys::catch(action.as_deref());
                self.send_keys("")?;
            }
            UserEvent::Ui(UiCommand::DropKey { action }) => {
                keys::set(&action, None);
                self.save_keys("")?;
            }
            UserEvent::Ui(UiCommand::ResetKeys) => {
                keys::reset();
                self.save_keys("")?;
            }
            UserEvent::KeyCaught(None) => self.send_keys("unfit")?,
            UserEvent::KeyCaught(Some(key)) => {
                if let Some(action) = keys::catching() {
                    keys::catch(None);
                    let loser = keys::set(action, Some(key)).unwrap_or_default();
                    self.save_keys(loser)?;
                }
            }
            UserEvent::Ui(UiCommand::StartParts(start)) => {
                self.change_settings(Settings { start, ..self.common.settings })?;
            }
            UserEvent::Ui(UiCommand::Background { picture }) => {
                if let Err(error) = self.set_background(picture) {
                    self.inform(&tr!(
                        "A háttérképet nem tudtam elmenteni.\n\n{error}",
                        "The background picture could not be saved.\n\n{error}"
                    ));
                }
                self.send_background()?;
            }
            UserEvent::Ui(UiCommand::SaveBackup { password }) => {
                let name = tr!("moray-mentés.moray", "moray-backup.moray");
                if let Some(file) = self.pick_file(Some(&name), BACKUP) {
                    let common = &self.common;
                    let saved =
                        backup::save(self.data(), &common.password_file, &common.store, &password.0, &file);
                    self.inform(&match saved {
                        Ok(()) => tr!(
                            "A mentés elkészült. Tedd biztonságos helyre, például egy pendrive-ra.\n\nA jelszava nélkül senki nem tudja megnyitni, te sem.",
                            "The backup is ready. Keep it in a safe place, such as a USB stick.\n\nWithout its password nobody can open it, not even you."
                        ),
                        Err(error) => {
                            tr!("Nem sikerült menteni.\n\n{error}", "The backup could not be saved.\n\n{error}")
                        }
                    });
                }
            }
            UserEvent::Ui(UiCommand::RestoreBackup { password }) => self.restore_backup(&password.0)?,
            UserEvent::Ui(UiCommand::ClearHistory) => {
                let question = tr!(
                    "Törlöd az összes előzményt?\n\nA könyvjelzők, az olvasólista, a kiemelések, a jegyzetek és a bejelentkezéseid megmaradnak.",
                    "Delete all history?\n\nYour bookmarks, reading list, highlights, notes and logins stay."
                );
                if self.confirm(&question) {
                    self.common.report.borrow_mut().take_unsaved();
                    self.common.store.clear_history()?;
                    self.common.closed.borrow_mut().clear();
                    self.ui.evaluate_script("window.askHistory?.()")?;
                }
            }
            UserEvent::Ui(UiCommand::ForgetSite) => self.ask_to_forget()?,
            UserEvent::Forget(page) => {
                self.extra_bar = None; // so one sees the site start anew
                self.layout()?;
                self.leave_site(&page)?;
                forget_site(&self.ui.webview(), &page, self.proxy.clone())?;
            }
            UserEvent::Forgotten(done) => {
                self.return_to_site();
                if !done {
                    self.inform(&tr!(
                        "Nem sikerült minden adatot törölni. Próbáld újra.",
                        "Some of the data could not be deleted. Try again."
                    ));
                }
            }
            UserEvent::Ui(UiCommand::NewTab) | UserEvent::Shortcut(Shortcut::NewTab) => {
                self.open_tab(BLANK)?;
            }
            UserEvent::Ui(UiCommand::ReopenTab) | UserEvent::Shortcut(Shortcut::ReopenTab) => {
                let last = self.common.closed.borrow_mut().pop();
                if let Some((url, _)) = last {
                    self.open_tab(&url)?;
                }
            }
            UserEvent::Ui(UiCommand::TakeClosed { url }) => {
                let mut closed = self.common.closed.borrow_mut();
                if let Some(at) = closed.iter().rposition(|(closed, _)| *closed == url) {
                    closed.remove(at);
                }
            }
            UserEvent::Ui(UiCommand::Gather) => self.gather(),
            UserEvent::Ui(UiCommand::PrivateWindow) | UserEvent::Shortcut(Shortcut::PrivateWindow) => {
                std::process::Command::new(std::env::current_exe()?).arg(PRIVATE).spawn()?;
            }
            UserEvent::Ui(UiCommand::Close { id }) => self.close_tabs(&[id])?,
            UserEvent::Shortcut(Shortcut::CloseTab) => {
                if let Some(id) = self.tabs.active().map(|tab| tab.id) {
                    self.close_tabs(&[id])?;
                }
            }
            UserEvent::Ui(UiCommand::Activate { id }) => {
                self.tabs.activate(id);
                self.show_active()?;
            }
            UserEvent::Shortcut(Shortcut::Cycle { forward }) => {
                self.tabs.cycle(forward);
                self.show_active()?;
            }
            UserEvent::Shortcut(Shortcut::ResetZoom) => {
                self.active_view().map_or(Ok(()), |view| view.zoom(1.0))?;
            }
            UserEvent::Shortcut(Shortcut::Tab(place)) => {
                self.tabs.activate_nth(place.into());
                self.show_active()?;
            }
            UserEvent::Shortcut(Shortcut::FocusAddress) => {
                self.peek = self.bare;
                self.layout()?;
                self.focus_address()?;
            }
            UserEvent::Ui(UiCommand::Go { text }) => {
                self.set_overview(false)?;
                if let (Some(url), Some(view)) =
                    (address::resolve(&text, self.common.settings.search), self.active_view())
                {
                    view.load_url(&url)?;
                    view.focus()?;
                }
            }
            UserEvent::Ui(UiCommand::Back) => self.active_view().map_or(Ok(()), WebView::go_back)?,
            UserEvent::Ui(UiCommand::Forward) => {
                self.active_view().map_or(Ok(()), WebView::go_forward)?;
            }
            UserEvent::Ui(UiCommand::Minimise) => self.window.set_minimized(true),
            UserEvent::Ui(UiCommand::ToggleMaximised) if self.bare => self.bare = false,
            UserEvent::Ui(UiCommand::ToggleMaximised) => self.window.set_maximized(!self.maximised),
            UserEvent::Ui(UiCommand::CloseWindow) => return Ok(false),
            UserEvent::Ui(UiCommand::ResizeTop) => self.window.drag_resize_window(ResizeDirection::North)?,
            UserEvent::Ui(UiCommand::Reload) => self.active_view().map_or(Ok(()), WebView::reload)?,
        }
        self.sync()?;
        Ok(self.tabs.active().is_some())
    }

    /// Icons are large next to the rest of the state, so they travel only when they change.
    fn send_icon(&self, tab: &Tab) -> Result<()> {
        let message = serde_json::to_string(&(tab.id, tab.icon.as_deref()))?;
        Ok(self.ui.evaluate_script(&format!("window.setIcon?.(...{message})"))?)
    }

    /// `outcome` is "unfit" for a key that cannot be a shortcut, or the action that lost its key.
    fn send_keys(&self, outcome: &str) -> Result<()> {
        let message = serde_json::to_string(&(keys::all(), keys::catching(), outcome))?;
        Ok(self.ui.evaluate_script(&format!("window.showKeys?.(...{message})"))?)
    }

    fn save_keys(&self, outcome: &str) -> Result<()> {
        if let Err(error) = keys::save(&self.common.settings_file.with_file_name("keys.json")) {
            self.inform(&tr!(
                "A billentyűket nem tudtam elmenteni, csak kilépésig érvényesek.\n\n{error}",
                "The shortcuts could not be saved. They last only until you quit.\n\n{error}"
            ));
        }
        self.send_keys(outcome)
    }

    fn show_downloads(&self) -> Result<()> {
        let spare = self.common.downloads.borrow_mut().spare_views();
        drop(spare);
        if self.extra_bar == Some(ExtraBar::Downloads) {
            self.layout()?; // the list may have grown
        }
        let list = serde_json::to_string(&self.common.downloads.borrow().show())?;
        Ok(self.ui.evaluate_script(&format!("window.showDownloads?.({list})"))?)
    }

    fn change_settings(&mut self, settings: Settings) -> Result<()> {
        self.common.ask_where.set(settings.ask_where);
        if settings.hide_notices != self.common.settings.hide_notices {
            self.common.hide_notices.send(settings.hide_notices)?;
        }
        let darkened = settings.dark_pages != self.common.settings.dark_pages;
        self.common.settings = settings;
        self.apply_language()?;
        self.apply_theme()?;
        if darkened {
            self.darken_all()?;
        }
        if let Err(error) = settings.save(&self.common.settings_file) {
            self.inform(&tr!(
                "A beállításokat nem tudtam elmenteni, csak kilépésig érvényesek.\n\n{error}",
                "The settings could not be saved. They last only until you quit.\n\n{error}"
            ));
        }
        self.layout()
    }

    fn darken_all(&self) -> Result<()> {
        self.views.values().try_for_each(|view| self.darken(view, &view.url()?))
    }

    /// The engine's own way: it turns colours, leaves pictures alone, and mostly leaves pages that are dark already.
    fn darken(&self, view: &WebView, page: &str) -> Result<()> {
        let on = self.common.settings.dark_pages && !self.common.sites.borrow().stays_light(page);
        let params = if on { serde_json::json!({ "enabled": true }) } else { serde_json::json!({}) };
        Ok(devtools(&view.webview(), w!("Emulation.setAutoDarkModeOverride"), &params, |_| ())?)
    }

    fn set_background(&self, picture: Option<String>) -> Result<()> {
        let Some(picture) = picture else { return Ok(std::fs::remove_file(&self.common.background_file)?) };
        let bytes = BASE64_STANDARD.decode(picture)?;
        if bytes.len() > MAX_BACKGROUND {
            return Err(tr!("túl nagy", "too big").into());
        }
        Ok(std::fs::write(&self.common.background_file, bytes)?)
    }

    /// Travels once, not with every change of the state. A private window keeps its own look.
    fn send_background(&self) -> Result<()> {
        let picture = std::fs::read(&self.common.background_file).ok().filter(|_| !self.common.private);
        let picture = picture.map(|bytes| BASE64_STANDARD.encode(bytes));
        let script = format!("window.setBackground?.({})", serde_json::to_string(&picture)?);
        Ok(self.ui.evaluate_script(&script)?)
    }

    fn toggle_mute(&mut self, id: TabId) -> Result<()> {
        let Some(tab) = self.tabs.get_mut(id) else { return Ok(()) };
        tab.muted = !tab.muted;
        // A released tab has no view; its next one starts muted.
        self.views.get(&id).map_or(Ok(()), |view| set_muted(view, tab.muted))
    }

    /// Keeps what is selected on this page. A private window keeps nothing.
    fn mark(&self, id: TabId, note: bool) -> Result<()> {
        let Some(view) = self.views.get(&id).filter(|_| !self.common.private) else { return Ok(()) };
        let (url, proxy) = (view.url()?, self.proxy.clone());
        if !store::is_web(&url) {
            return Ok(());
        }
        let script = concat!("(", include_str!("../ui/marks.js"), ")()");
        Ok(ask_page(&view.webview(), script, move |found| {
            let passage = found.and_then(|found| serde_json::from_value::<store::Passage>(found).ok());
            if let Some(passage) = passage.filter(|passage| passage.quote.len() < LONGEST_MARK) {
                post(&proxy, UserEvent::Marked(id, url, note, passage));
            }
        })?)
    }

    /// Colours the highlighted passages of a page; `even_none` also takes away the last one.
    fn draw_marks(&self, id: TabId, even_none: bool) -> Result<()> {
        let Some(view) = self.views.get(&id).filter(|_| !self.common.private) else { return Ok(()) };
        let passages = self.common.store.passages(&view.url()?)?;
        if passages.is_empty() && !even_none {
            return Ok(());
        }
        let passages = serde_json::to_string(&passages)?;
        Ok(view.evaluate_script(&format!("({})({passages})", include_str!("../ui/marks.js")))?)
    }

    fn redraw_marks(&self, page: &str) -> Result<()> {
        for (id, view) in &self.views {
            if view.url()?.split('#').next() == Some(page) {
                self.draw_marks(*id, true)?;
            }
        }
        Ok(())
    }

    /// Floats a page over the one shown, with everything that a tab does for a page.
    fn open_quick(&mut self, url: &str) -> Result<()> {
        self.close_quick()?;
        self.open_palette(false)?;
        let mut tab = Tab::new();
        url.clone_into(&mut tab.url);
        let view = self.build_view(tab.id, url)?;
        self.views.insert(tab.id, view);
        self.quick = Some(tab);
        self.rows = 0;
        self.cut_out(None)?; // until its place is known
        self.layout()?;
        self.sync()?;
        self.focus_page()
    }

    fn close_quick(&mut self) -> Result<()> {
        let Some(tab) = self.quick.take() else { return Ok(()) };
        self.common.report.borrow_mut().new_page(tab.id);
        if let Some(view) = self.views.remove(&tab.id) {
            view.set_visible(false)?;
            self.common.downloads.borrow_mut().keep(tab.id, view)?;
        }
        self.senders.remove(&tab.id);
        self.layout()?;
        shape(&self.ui, &[])?;
        self.focus_page()
    }

    /// Takes what the floating page tells about itself; everything else goes on.
    fn note_quick(&mut self, event: UserEvent) -> Result<Option<UserEvent>> {
        let Some(tab) = &mut self.quick else { return Ok(Some(event)) };
        let id = tab.id;
        match event {
            UserEvent::Title(of, title) if of == id => {
                if !self.common.private {
                    log(self.common.store.set_title(&tab.url, &title));
                }
                tab.title = title;
            }
            UserEvent::Icon(of, page, icon) if of == id => {
                tab.icon = icon.map(Rc::from);
                if tab.icon.is_some() && !self.common.private {
                    log(self.common.store.set_icon(&page, tab.icon.as_deref()));
                }
            }
            UserEvent::Playing(of, playing) if of == id => tab.set_playing(playing),
            UserEvent::SourceChanged(of, _) if of == id => {
                let Some(view) = self.views.get(&id) else { return Ok(None) };
                tab.url = view.url()?;
                if !self.common.private {
                    log(self.common.store.visit(&tab.url));
                }
                let page = tab.url.clone();
                self.apply_zoom(view, &page)?;
                if self.common.settings.dark_pages {
                    self.darken(view, &page)?;
                }
            }
            event => return Ok(Some(event)),
        }
        self.render()?;
        Ok(None)
    }

    fn open_palette(&mut self, open: bool) -> Result<()> {
        if open == self.palette {
            return Ok(());
        }
        if open {
            self.close_quick()?;
        }
        self.palette = open;
        self.rows = 0;
        if open && !self.is_covered() {
            self.cut_out(None)?; // until its place is known
        }
        self.layout()?;
        if open {
            return Ok(self.ui.focus()?);
        }
        shape(&self.ui, &[])?;
        self.focus_page()
    }

    /// Leaves only our bar and `area` of our view, which now lies over the whole page.
    fn cut_out(&self, area: Option<Area>) -> Result<()> {
        if self.is_covered() {
            return shape(&self.ui, &[]);
        }
        let rows = self.rows as f64 * ROW_HEIGHT;
        let bar = if self.is_hidden() {
            EDGE
        } else {
            f64::from(self.ui_height()) / self.window.scale_factor() + rows
        };
        let width = f64::from(self.window.inner_size().width) / self.window.scale_factor();
        let bar = Area { width, height: bar, ..Area::default() };
        let scale = self.window.scale_factor();
        let side = (!self.is_hidden() && self.side() > 0.0).then(|| Area {
            width: self.side(),
            height: f64::from(self.window.inner_size().height) / self.window.scale_factor(),
            ..Area::default()
        });
        let parts = [Some((bar, 0.0)), side.map(|side| (side, 0.0)), area.map(|area| (area, CORNER))];
        let parts: Vec<_> = parts
            .into_iter()
            .flatten()
            .map(|(area, corner)| {
                let px = |value: f64| (value * scale).round() as i32;
                let part = RECT {
                    left: px(area.x),
                    top: px(area.y),
                    right: px(area.x + area.width),
                    bottom: px(area.y + area.height),
                };
                (part, px(corner))
            })
            .collect();
        shape(&self.ui, &parts)
    }

    /// Tells the page to do `what`, if anything, and asks what it plays.
    fn ask_media(&self, id: TabId, what: &str) -> Result<()> {
        let Some(view) = self.views.get(&id) else { return Ok(()) };
        let proxy = self.proxy.clone();
        Ok(view.evaluate_script_with_callback(&format!("window.__morayMedia?.('{what}')"), move |said| {
            post(&proxy, UserEvent::Media(id, said));
        })?)
    }

    /// Windows' own menu, because our strip is too low to hold one. Rows without a text are lines.
    /// The event of the chosen row arrives like any other. The menu has a thread of its own, so
    /// pages and downloads go on while it is open.
    fn choose(&self, rows: Vec<MenuRow>, at: POINT, align: TRACK_POPUP_MENU_FLAGS) {
        let (proxy, window) = (self.proxy.clone(), self.window.hwnd());
        std::thread::spawn(move || match show_menu(&rows, at, align, window) {
            Ok((chosen, refocus)) => {
                if refocus {
                    post(&proxy, UserEvent::MenuClosed);
                }
                if let Some((.., Some(event))) = chosen.and_then(|index| rows.into_iter().nth(index)) {
                    post(&proxy, event);
                }
            }
            Err(error) => eprintln!("menu: {error}"),
        });
    }

    fn tab_menu(&self, id: TabId, other_window: bool) -> Result<()> {
        let enabled = |any| if any { MF_STRING } else { MF_GRAYED };
        let Some(tab) = self.tabs.get(id) else { return Ok(()) };
        let row = |text: &str, flags, action| (text.into(), flags, Some(UserEvent::Tab(id, action)));
        let mut rows = vec![
            row(
                &if tab.pinned {
                    tr!("&Rögzítés feloldása", "Un&pin")
                } else {
                    tr!("&Rögzítés", "&Pin")
                },
                MF_STRING,
                TabAction::Pin,
            ),
            row(
                &if tab.muted { tr!("&Hang bekapcsolása", "Un&mute") } else { tr!("&Némítás", "&Mute") },
                MF_STRING,
                TabAction::Mute,
            ),
            row(&tr!("Lap &megkettőzése", "&Duplicate tab"), MF_STRING, TabAction::Duplicate),
            row(
                &tr!("Mentés &későbbre", "&Save for later"),
                enabled(store::is_web(&tab.url)),
                TabAction::SaveLater,
            ),
            line(),
            row(&tr!("Lap &bezárása", "&Close tab"), MF_STRING, TabAction::Close),
            row(
                &tr!("&Többi lap bezárása", "Close &other tabs"),
                enabled(!self.tabs.others(id, false).is_empty()),
                TabAction::CloseOthers { only_right: false },
            ),
            row(
                &tr!("&Jobbra lévő lapok bezárása", "Close tabs to the &right"),
                enabled(!self.tabs.others(id, true).is_empty()),
                TabAction::CloseOthers { only_right: true },
            ),
        ];
        if !tab.pinned {
            rows.extend([
                line(),
                row(
                    &tr!("Áthelyezés &új csoportba…", "Move to a new &group…"),
                    MF_STRING,
                    TabAction::NewGroup,
                ),
            ]);
            rows.extend(self.tabs.groups().into_iter().filter(|name| *name != tab.group).map(|name| {
                let shown = if name.is_empty() { tr!("Lapok", "Tabs") } else { name.replace('&', "&&") };
                row(
                    &tr!("Áthelyezés ide: {shown}", "Move to: {shown}"),
                    MF_STRING,
                    TabAction::MoveTo(name.to_owned()),
                )
            }));
        }
        rows.extend([
            line(),
            row(
                &tr!("Áthelyezés új a&blakba", "Move to a new &window"),
                enabled(self.tabs.iter().count() > 1),
                TabAction::NewWindow,
            ),
        ]);
        if other_window {
            rows.push(row(
                &tr!("Áthelyezés a más&ik ablakba", "Move to the o&ther window"),
                MF_STRING,
                TabAction::OtherWindow,
            ));
        }
        rows.push(line());
        let active = self.tabs.active().map(|tab| tab.id);
        rows.push(if self.split.as_ref().is_some_and(|split| split.pair.contains(&id)) {
            row(&tr!("&Osztott nézet bezárása", "End sp&lit view"), MF_STRING, TabAction::Unsplit)
        } else if active == Some(id) {
            let possible = tab.url != BLANK && self.previous_tab().is_some();
            row(
                &tr!("&Osztott nézet az előző lappal", "Sp&lit view with the last tab"),
                enabled(possible),
                TabAction::Split,
            )
        } else {
            let possible = tab.url != BLANK && !self.start;
            row(
                &tr!("&Osztott nézet ezzel a lappal", "Sp&lit view with this tab"),
                enabled(possible),
                TabAction::Split,
            )
        });
        rows.push(row(
            &tr!("Lapok rendezése &webhely szerint", "&Arrange tabs by website"),
            enabled(!self.tabs.others(id, false).is_empty()),
            TabAction::Gather,
        ));
        let mut at = POINT::default();
        // SAFETY: the pointers are valid locals and the window is ours. Windows keeps the place of
        // the mouse to itself on a desktop that is not in front; the corner of the window will do.
        unsafe {
            if GetCursorPos(&mut at).is_err() {
                ClientToScreen(self.hwnd(), &mut at).ok()?;
            }
        }
        self.choose(rows, at, TPM_LEFTALIGN);
        Ok(())
    }

    fn gather(&mut self) {
        self.tabs.gather(|one, other| block::host(other).is_some_and(|host| block::same_site(one, &host)));
    }

    /// The tab may have gone or changed while its menu was open.
    fn act_on_tab(&mut self, id: TabId, action: TabAction) -> Result<()> {
        let Some(tab) = self.tabs.get(id) else { return Ok(()) };
        let url = tab.url.clone();
        match action {
            TabAction::Pin => self.tabs.toggle_pin(id),
            TabAction::Mute => self.toggle_mute(id)?,
            TabAction::Duplicate => {
                self.tabs.activate(id); // a new tab opens next to the active one
                self.open_tab(&url)?;
            }
            TabAction::SaveLater => self.save_later(id)?,
            TabAction::Close => self.close_tabs(&[id])?,
            TabAction::CloseOthers { only_right } => self.close_tabs(&self.tabs.others(id, only_right))?,
            TabAction::NewGroup => {
                self.set_overview(true)?;
                self.ui.focus()?;
                self.sync()?;
                let script = format!("window.nameGroup?.({})", serde_json::to_string(&id)?);
                self.ui.evaluate_script(&script)?;
            }
            TabAction::MoveTo(name) => self.tabs.set_group(id, &name),
            TabAction::Split => {
                self.split_with(id);
                self.show_active()?;
            }
            TabAction::Unsplit => self.split = None,
            TabAction::Gather => self.gather(),
            TabAction::NewWindow | TabAction::OtherWindow => {} // in `carry.rs`
        }
        Ok(())
    }

    /// What is not needed all the time. `right` and `bottom` are those of the button, in the strip.
    fn main_menu(&self, right: f64, bottom: f64) -> Result<()> {
        let on_page = if self.active_view().is_some() && !self.start { MF_STRING } else { MF_GRAYED };
        let bar = |bar| if self.extra_bar == Some(bar) { MF_CHECKED } else { MF_STRING };
        let later = self.tabs.active().filter(|tab| store::is_web(&tab.url));
        let row =
            |text: &str, flags, command: Option<UiCommand>| (text.into(), flags, command.map(UserEvent::Ui));
        // Windows sets what follows the tab apart.
        let with_key = |text: String, shortcut| format!("{text}\t{}", keys::text(shortcut));
        let mut rows = vec![
            row(
                &with_key(tr!("&Privát ablak", "&Private window"), Shortcut::PrivateWindow),
                MF_STRING,
                Some(UiCommand::PrivateWindow),
            ),
            line(),
            row(
                &with_key(tr!("&Olvasó nézet", "&Reading view"), Shortcut::Reader),
                on_page,
                Some(UiCommand::ToggleReader),
            ),
            row(&tr!("&Keresés az oldalon\tCtrl+F", "&Find on page\tCtrl+F"), on_page, Some(UiCommand::Find)),
            row(
                &tr!("&Zavaró elem elrejtése", "&Hide an annoying element"),
                on_page | bar(ExtraBar::Hiding),
                Some(UiCommand::ToggleHiding),
            ),
            row(
                &tr!("Mentés ké&sőbbre", "&Save for later"),
                if later.is_some() { MF_STRING } else { MF_GRAYED },
                later.map(|tab| UiCommand::SaveLater { id: tab.id }),
            ),
            row(&tr!("Kép a kép&ben", "P&icture in picture"), on_page, Some(UiCommand::PictureInPicture)),
            row(
                &tr!("Képernyőkép az &egész oldalról…", "Pictur&e of the whole page…"),
                on_page,
                Some(UiCommand::SaveWholePage),
            ),
            row(
                &if later.is_some_and(|tab| self.common.apps.borrow().name(&tab.url).is_some()) {
                    tr!("&Alkalmazás törlése…", "Remove &app…")
                } else {
                    tr!("Webhely &alkalmazásként…", "Site as an &app…")
                },
                if later.is_some() && !self.common.private { MF_STRING } else { MF_GRAYED },
                Some(UiCommand::ToggleApp),
            ),
            row(
                &with_key(tr!("Oszto&tt nézet", "Sp&lit view"), Shortcut::Split),
                match self.shown.len() {
                    2 => MF_CHECKED,
                    _ if on_page == MF_STRING && self.previous_tab().is_some() => MF_STRING,
                    _ => MF_GRAYED,
                },
                Some(UiCommand::ToggleSplit),
            ),
            row(
                &with_key(tr!("Zavartala&n nézet", "Page o&nly"), Shortcut::Bare),
                if self.bare { MF_CHECKED } else { MF_STRING },
                Some(UiCommand::ToggleBare),
            ),
            row(&with_key(tr!("N&yomtatás…", "P&rint…"), Shortcut::Print), on_page, Some(UiCommand::Print)),
            row(
                &tr!("Szólj, &ha változik…", "Tell me when it &changes…"),
                if later.is_some() && !self.common.private {
                    MF_STRING | bar(ExtraBar::Watch)
                } else {
                    MF_GRAYED
                },
                Some(UiCommand::ToggleWatch),
            ),
            line(),
            row(
                &with_key(tr!("Előz&mények", "Hist&ory"), Shortcut::History),
                bar(ExtraBar::History),
                Some(UiCommand::ToggleHistory),
            ),
            row(
                &with_key(tr!("Kön&yvjelzők", "&Bookmarks"), Shortcut::Bookmarks),
                bar(ExtraBar::Bookmarks),
                Some(UiCommand::ToggleBookmarks),
            ),
            row(
                &tr!("Kiemelések és je&gyzetek", "Highli&ghts and notes"),
                bar(ExtraBar::Marks),
                Some(UiCommand::ToggleMarks),
            ),
            row(
                &tr!("&Jelszavak", "Pass&words"),
                bar(ExtraBar::Passwords),
                Some(UiCommand::Passwords(PasswordCommand::Toggle)),
            ),
            row(
                &tr!("Memó&riahasználat", "&Memory use"),
                bar(ExtraBar::Memory),
                Some(UiCommand::ToggleMemory),
            ),
            row(
                &tr!("&Takarékos mód", "Memory sa&ver"),
                if self.common.settings.saver { MF_CHECKED } else { MF_STRING },
                Some(UiCommand::ToggleSaver),
            ),
            row(
                &with_key(tr!("Beá&llítások", "Se&ttings"), Shortcut::Settings),
                bar(ExtraBar::Settings),
                Some(UiCommand::ToggleSettings),
            ),
            line(),
            row(&tr!("K&ilépés (minden ablak)", "E&xit (all windows)"), MF_STRING, Some(UiCommand::Quit)),
        ];
        if self.common.settings.dark_pages {
            let light = later.is_some_and(|tab| self.common.sites.borrow().stays_light(&tab.url));
            let text = tr!("Ez a &webhely maradjon világos", "Keep this site li&ght");
            let flags = on_page | if light { MF_CHECKED } else { MF_STRING };
            rows.insert(SITE_ROWS, row(&text, flags, Some(UiCommand::ToggleLight)));
        }
        let mut at = POINT { x: self.scaled(right) as i32, y: self.scaled(bottom) as i32 };
        // SAFETY: the pointer is a valid local and the window is ours.
        unsafe { ClientToScreen(self.hwnd(), &mut at).ok()? };
        self.choose(rows, at, TPM_RIGHTALIGN);
        Ok(())
    }

    fn toggle_app(&mut self) -> Result<()> {
        let (Some(view), Some(tab)) = (self.active_view(), self.tabs.active()) else { return Ok(()) };
        let page = tab.url.clone();
        let name = self.common.apps.borrow().name(&page).map(str::to_owned);
        if let Some(name) = name {
            let question = tr!(
                "Törlöd a(z) „{name}” alkalmazást?\n\nCsak a külön ablaka és a Start menüs ikonja tűnik el. A bejelentkezésed megmarad.",
                "Remove the app “{name}”?\n\nOnly its own window and its Start menu icon go. You stay logged in."
            );
            if self.confirm(&question)
                && let Err(error) = self.common.apps.borrow_mut().remove(&page)
            {
                self.inform(&tr!("Nem tudtam törölni.\n\n{error}", "It could not be removed.\n\n{error}"));
            }
            return Ok(());
        }
        let (proxy, icon) = (self.proxy.clone(), tab.icon.as_deref().map(str::to_owned));
        Ok(ask_page(&view.webview(), include_str!("../ui/app.js"), move |found| {
            post(&proxy, UserEvent::AppFound(page, icon, found.unwrap_or_default()));
        })?)
    }

    /// The page only proposes. Its picture is drawn again by our own view, so Windows gets a harmless one.
    fn draw_app_icon(&self, page: &str, small: Option<&str>, found: &serde_json::Value) -> Result<()> {
        let Ok(site) = url::Url::parse(page) else { return Ok(()) };
        let text = |name: &str| found[name].as_str().unwrap_or_default();
        let start = url::Url::parse(text("start")).ok().filter(|start| start.origin() == site.origin());
        let start = start.or(site.join("/").ok()).ok_or("no address")?;
        let name = match text("name") {
            "" => site.host_str().unwrap_or_default().trim_start_matches("www."),
            name => name,
        };
        let name = file_name(&name.chars().filter(|c| !is_invisible(*c)).take(40).collect::<String>());
        let big = Some(text("icon"))
            .filter(|icon| icon.starts_with("data:image/png;base64,") && icon.len() < MAX_APP_ICON);
        let message = serde_json::to_string(&(name, start.as_str(), big, small))?;
        Ok(self.ui.evaluate_script(&format!("window.drawAppIcon?.(...{message})"))?)
    }

    fn add_app(&mut self, name: &str, url: &str, icon: &str) {
        let host = block::host(url).unwrap_or_default();
        let question = tr!(
            "Külön alkalmazás legyen a(z) „{name}”?\n\nWebhely: {host}\n\n\
             Saját ablakot és ikont kap a Start menüben, fülek nélkül. A bejelentkezésed közös marad a böngészővel.",
            "Make “{name}” an app?\n\nSite: {host}\n\n\
             It gets its own window without tabs, and an icon in the Start menu. It shares your login with the browser."
        );
        if !self.confirm(&question) {
            return;
        }
        let added = BASE64_STANDARD
            .decode(icon)
            .map_err(Into::into)
            .and_then(|png| self.common.apps.borrow_mut().add(url, name, &png));
        self.inform(&match added {
            Ok(()) => tr!(
                "Kész. A Start menüben a „{}” mappában találod: {name}",
                "Done. It is in the Start menu, in the folder “{}”: {name}",
                install::app_folder()
            ),
            Err(error) => tr!("Nem tudtam létrehozni.\n\n{error}", "It could not be made.\n\n{error}"),
        });
    }

    fn measure_memory(&self) -> Result<()> {
        if self.extra_bar != Some(ExtraBar::Memory) {
            return Ok(());
        }
        let proxy = self.proxy.clone();
        Ok(memory::measure(&self.environment, move |processes| post(&proxy, UserEvent::Memory(processes)))?)
    }

    fn show_memory(&self, processes: &[memory::Process]) -> Result<()> {
        let (by_frame, engine) = memory::by_tab(processes);
        let mut rows = Vec::new();
        for tab in self.tabs.iter() {
            let mut frame = 0;
            if let Some(view) = self.views.get(&tab.id) {
                // SAFETY: the out-pointer is a valid local and `view` is alive.
                unsafe { view.webview().cast::<ICoreWebView2_20>()?.FrameId(&mut frame)? };
            }
            let keep = if tab.rest == Rest::Released {
                Some(tr!("Már nem használ memóriát", "Uses no memory any more"))
            } else if tab.hidden_since.is_none() {
                Some(tr!("Ez a lap van előtted", "The tab in front of you"))
            } else if self.is_busy(tab.id)? {
                Some(tr!("Hang szól vagy letöltés fut rajta", "Playing sound or downloading"))
            } else if tab.rest == Rest::Asleep && tab.typed {
                Some(tr!("Beírt szöveg van rajta, ezért csak alszik", "Holds typed text, so it only sleeps"))
            } else {
                None
            };
            let bytes = by_frame.get(&frame).copied().unwrap_or_default();
            rows.push(UiMemory { id: tab.id, title: &tab.title, bytes, keep });
        }
        rows.sort_by_key(|row| std::cmp::Reverse(row.bytes));
        let all = engine + memory::private_bytes(std::process::id());
        self.layout()?; // the list may have grown
        let message = serde_json::to_string(&(rows, all))?;
        Ok(self.ui.evaluate_script(&format!("window.showMemory?.(...{message})"))?)
    }

    /// Gives back the memory of a background tab now, but never loses typed text.
    fn free_tab(&mut self, id: TabId) -> Result<()> {
        let (Some(view), Some(tab)) = (self.views.get(&id), self.tabs.get(id)) else { return Ok(()) };
        if tab.hidden_since.is_none() || self.is_busy(id)? {
            return Ok(());
        }
        let proxy = self.proxy.clone();
        if tab.rest == Rest::Asleep {
            // A sleeping page cannot answer, but it did before it fell asleep.
            post(&proxy, UserEvent::Free(id, tab.typed, tab.scroll));
            return Ok(());
        }
        Ok(view.evaluate_script_with_callback(BEFORE_REST, move |said| {
            if let Some((typed, scroll)) = before_rest(&said) {
                post(&proxy, UserEvent::Free(id, typed, scroll));
            }
        })?)
    }

    fn ask_to_forget(&self) -> Result<()> {
        let page = self.tabs.active().map(|tab| tab.url.clone()).filter(|url| store::is_web(url));
        let Some((page, host)) = page.and_then(|page| block::host(&page).map(|host| (page, host))) else {
            return Ok(());
        };
        if self.common.downloads.borrow().is_running() {
            self.inform(&tr!(
                "Előbb várd meg, amíg a letöltés befejeződik.",
                "Wait for the download to finish first."
            ));
            return Ok(());
        }
        let question = tr!(
            "Törlöd, amit ez a webhely a gépeden tárol?\n\n{host}\n\nItt kijelentkezel, és a webhely nyitott lapjai újratöltődnek. A többi webhelyen bejelentkezve maradsz. Az elmentett jelszavak, a könyvjelzők és az előzmények megmaradnak.",
            "Delete what this site has stored on your computer?\n\n{host}\n\nYou will be logged out of it, and its open tabs will load again. You stay logged in to other sites. Saved passwords, bookmarks and history stay."
        );
        if self.confirm(&question) {
            post(&self.proxy, UserEvent::Forget(page));
        }
        Ok(())
    }

    /// Drops every page of a site: an open one could store its data again.
    fn leave_site(&mut self, page: &str) -> Result<()> {
        let same = |url: &str| block::host(url).is_some_and(|host| block::same_site(page, &host));
        if self.quick.as_ref().is_some_and(|tab| same(&tab.url)) {
            self.close_quick()?;
        }
        let ids: Vec<_> = self.tabs.iter().filter(|tab| same(&tab.url)).map(|tab| tab.id).collect();
        ids.into_iter().for_each(|id| self.release(id));
        Ok(())
    }

    /// The next `sync` builds the visible pages that are gone; the others wait until they are shown.
    fn return_to_site(&mut self) {
        if self.shown.iter().any(|id| !self.views.contains_key(id)) {
            self.shown.clear();
        }
    }

    fn release(&mut self, id: TabId) {
        if let Some(tab) = self.tabs.get_mut(id) {
            (tab.rest, tab.playing, tab.held) = (Rest::Released, false, None);
            self.views.remove(&id);
            self.senders.remove(&id);
        }
    }

    fn pick_element(&mut self) -> Result<()> {
        if let Some(id) = self.tabs.active().filter(|tab| tab.url != BLANK).map(|tab| tab.id)
            && let Some(view) = self.views.get(&id)
        {
            view.evaluate_script(include_str!("../ui/picker.js"))?;
            view.focus()?; // so that Esc reaches it
            self.picking = Some(id);
        }
        Ok(())
    }

    /// Remembers this page, or a part of it, and looks at it for the first time.
    fn watch(&mut self, part: &str) -> Result<()> {
        if let Some(tab) = self.tabs.active().filter(|tab| store::is_web(&tab.url)) {
            self.common.store.watch(&tab.url, &tab.title, part)?;
        }
        self.look_at_pages()
    }

    /// Loads the next watched page that is due, unseen and one at a time.
    // ponytail: a whole page also changes when only its adverts or a clock do; choosing a part avoids that
    fn look_at_pages(&mut self) -> Result<()> {
        self.look.take_if(|look| look.since.elapsed() > LONGEST_LOOK);
        if self.common.private || self.common.app || self.look.is_some() {
            return Ok(());
        }
        let Some((id, url, part)) = self.common.store.next_watch()? else { return Ok(()) };
        let Ok(address) = url::Url::parse(&url) else { return Ok(()) };
        let site = address[url::Position::BeforeHost..url::Position::AfterPort].to_owned();
        let (proxy, main_url) = (self.proxy.to(self.number()), Rc::new(RefCell::new(url.clone())));
        let navigating = main_url.clone();
        let view = WebViewBuilder::new()
            .with_environment(self.environment.clone())
            .with_visible(false)
            .with_focused(false)
            .with_autoplay(false)
            .with_bounds(Rect {
                position: PhysicalPosition::new(0, 0).into(),
                size: PhysicalSize::new(1280, 900).into(),
            })
            .with_navigation_handler(move |url| {
                let allowed = store::is_web(&url);
                if allowed {
                    *navigating.borrow_mut() = url;
                }
                allowed
            })
            .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
            .with_download_started_handler(|_, _| false)
            .with_on_page_load_handler(move |event, _| {
                if matches!(event, PageLoadEvent::Finished) {
                    post(&proxy, UserEvent::WatchLoaded(id));
                }
            })
            .build_as_child(&self.window)?;
        keep_quiet(&view)?;
        let (blocker, no_sale) = (self.common.blocker.clone(), self.common.settings.no_sale);
        // Its numbers are of no tab, and so they are not kept.
        attach_blocker(&view, Tab::new().id, blocker, Rc::default(), main_url, no_sale)?;
        view.load_url(&url)?;
        self.look = Some(Look { id, part, site, view, since: Instant::now() });
        Ok(())
    }

    fn stop_picking(&mut self) -> Result<()> {
        let view = self.picking.take().and_then(|id| self.views.get(&id));
        Ok(view.map_or(Ok(()), |view| view.evaluate_script("window.__morayPick?.()"))?)
    }

    /// Brings open pages of the same site in line with what the user hides there.
    fn apply_hidden(&self, page: &str) -> Result<()> {
        for view in self.views.values() {
            if block::host(&view.url()?) == block::host(page) {
                set_hidden(view, &self.common.hidden.borrow().css(page))?;
            }
        }
        Ok(())
    }

    /// Opens the engine's own find bar. A focused page does this by itself on Ctrl+F;
    /// the tab strip has to ask.
    fn find_in_page(&self) -> Result<()> {
        let Some(view) = self.active_view() else { return Ok(()) };
        view.focus()?;
        let started = FindStartCompletedHandler::create(Box::new(|result| result));
        // SAFETY: `view` is alive and we are on its thread.
        unsafe {
            let options = view.environment().cast::<ICoreWebView2Environment15>()?.CreateFindOptions()?;
            view.webview().cast::<ICoreWebView2_28>()?.Find()?.Start(&options, &started)?;
        }
        Ok(())
    }

    fn suggest(&mut self, text: &str) -> Result<()> {
        let pages = self.common.store.find(text)?;
        // `ui/index.html` shows its last line, the commands, by the same rule.
        let any = !pages.is_empty() || text.is_empty();
        self.rows = if any { (pages.len() + 1).min(MAX_ROWS) } else { 0 };
        self.ui.evaluate_script(&format!("window.suggest?.({})", serde_json::to_string(&pages)?))?;
        self.layout()
    }

    /// Returns what to tell the user, or `None` if they changed their mind.
    fn restore_backup(&mut self, password: &str) -> Result<()> {
        let Some(file) = self.pick_file(None, BACKUP) else { return Ok(()) };
        let question = tr!(
            "Visszatöltöd a mentést?\n\nA beállítások, a gyorsbillentyűk és a webhelyekhez tartozó választásaid a mentésben lévőkre cserélődnek. A könyvjelzők, az olvasólista, a kiemelések és a jelszavak a mostaniak mellé kerülnek, semmi nem törlődik közülük.",
            "Restore the backup?\n\nYour settings, shortcuts and choices for single sites are replaced by those in the backup. Bookmarks, the reading list, highlights and passwords are added to those you have; none of them is deleted."
        );
        if !self.confirm(&question) {
            return Ok(());
        }
        let data = self.data().to_owned();
        let common = &self.common;
        if let Err(error) = backup::restore(&data, &common.password_file, &common.store, password, &file) {
            self.inform(&tr!(
                "Nem sikerült visszatölteni.\n\n{error}",
                "It could not be restored.\n\n{error}"
            ));
            return Ok(());
        }
        *common.sites.borrow_mut() = Sites::load(&data.join("sites.json"), true);
        *common.hidden.borrow_mut() = Hidden::load(&data.join("hidden.json"), true);
        common.blocker.reload();
        keys::load(&data.join("keys.json"));
        self.change_settings(Settings::load(&common.settings_file))?;
        self.show_restored()?;
        self.inform(&tr!("A mentés visszatöltve.", "The backup is restored."));
        Ok(())
    }

    /// For every window, after the files of the profile were replaced.
    fn show_restored(&mut self) -> Result<()> {
        self.send_background()?;
        self.send_keys("")?;
        self.apply_zooms(None)?;
        self.set_youtube_scripts()?;
        self.darken_all()?;
        self.sync()
    }

    fn import_bookmarks(&mut self) -> Result<Option<String>> {
        let base = std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA is not set")?;
        let pages = chrome::bookmarks(&PathBuf::from(base).join("Google/Chrome/User Data"))?;
        if pages.is_empty() {
            return Ok(Some(tr!(
                "Nem találtam könyvjelzőt a Chrome-ban.",
                "There are no bookmarks in Chrome."
            )));
        }
        let question = tr!(
            "{} könyvjelzőt találtam a Chrome-ban. Átveszed őket?\n\n\
             A mappáikkal együtt jönnek át. A Chrome-ban semmi nem változik.",
            "Bookmarks found in Chrome: {}. Import them?\n\n\
             They bring their folders along. Nothing changes in Chrome.",
            pages.len()
        );
        if !self.confirm(&question) {
            return Ok(None);
        }
        let (added, moved) = self.common.store.add_bookmarks(&pages)?;
        let sorted = if moved == 0 {
            String::new()
        } else {
            tr!(" {moved} korábbi a mappájába került.", " Put into their folders: {moved}.")
        };
        Ok(Some(tr!(
            "{added} új könyvjelző.{sorted} A címsorba gépelve keresheted őket.",
            "New bookmarks: {added}.{sorted} Type in the address bar to find them."
        )))
    }

    fn data(&self) -> &Path {
        self.common.settings_file.parent().expect("the file is in the folder of our data")
    }

    fn list_extensions(&self) -> Result<()> {
        let proxy = self.proxy.clone();
        Ok(extensions::list(&self.ui.webview(), self.data(), move |list| {
            post(&proxy, UserEvent::Extensions(list))
        })?)
    }

    /// Only for the usual windows: a private one has a profile without extensions.
    fn change_extensions(&mut self, command: ExtensionCommand) -> Result<()> {
        if self.common.private {
            return Ok(());
        }
        let proxy = self.proxy.clone();
        let changed = move || post(&proxy, UserEvent::ExtensionsChanged);
        match command {
            ExtensionCommand::List => self.list_extensions()?,
            ExtensionCommand::Add => {
                let Some(file) = self.pick_file(None, PACKAGE) else { return Ok(()) };
                let (data, proxy) = (self.data().to_owned(), self.proxy.clone());
                std::thread::spawn(move || {
                    let package = extensions::unpack(&data, &file).map_err(|error| error.to_string());
                    post(&proxy, UserEvent::Unpacked(package));
                });
            }
            ExtensionCommand::Enable { id, on } => extensions::enable(&self.ui.webview(), id, on, changed)?,
            ExtensionCommand::Remove { id, name } => {
                if self.confirm(&tr!(
                    "Törlöd ezt a bővítményt a beállításaival együtt?\n\n{name}",
                    "Remove this extension and its settings?\n\n{name}"
                )) {
                    extensions::remove(&self.ui.webview(), self.data(), id, changed)?;
                }
            }
            ExtensionCommand::Open { url } => {
                if url.starts_with("chrome-extension://") {
                    self.open_tab(&url)?;
                }
            }
        }
        Ok(())
    }

    fn add_extension(&self, package: std::result::Result<extensions::Package, String>) -> Result<()> {
        let package = match package {
            Ok(package) => package,
            Err(error) => {
                self.inform(&error);
                return Ok(());
            }
        };
        let (name, version) = (&package.name, &package.version);
        let reach = if extensions::is_everywhere(&package.sites) {
            tr!(
                "Minden oldalt láthat és módosíthat, azt is, amit beírsz, például a jelszavaidat.",
                "It can see and change every page, and what you type there, such as passwords."
            )
        } else if package.sites.is_empty() {
            tr!("Nem kér hozzáférést egyetlen oldalhoz sem.", "It does not ask for access to any site.")
        } else {
            let sites = package.sites.iter().take(8).cloned().collect::<Vec<_>>().join("\n");
            let more = if package.sites.len() > 8 { "\n…" } else { "" };
            tr!(
                "Ezeken az oldalakon mindent láthat és módosíthat:\n{sites}{more}",
                "On these sites it can see and change everything:\n{sites}{more}"
            )
        };
        if !self.confirm(&tr!(
            "Hozzáadod ezt a bővítményt?\n\n{name} {version}\n\n{reach}\n\nCsak olyat adj hozzá, amelynek a készítőjében megbízol.",
            "Add this extension?\n\n{name} {version}\n\n{reach}\n\nOnly add it if you trust who made it."
        )) {
            extensions::discard(self.data());
            return Ok(());
        }
        let proxy = self.proxy.clone();
        let added = move |result| post(&proxy, UserEvent::ExtensionAdded(result));
        if let Err(error) = extensions::install(&self.ui.webview(), self.data(), &package, added) {
            self.inform(&tr!(
                "Nem tudtam telepíteni a bővítményt.\n\n{error}",
                "The extension could not be installed.\n\n{error}"
            ));
        }
        Ok(())
    }

    fn change_bookmarks(&self, command: BookmarkCommand) -> Result<()> {
        let store = &self.common.store;
        match command {
            BookmarkCommand::List => {}
            BookmarkCommand::Name { url, name } => store.name_bookmark(&url, &name)?,
            BookmarkCommand::Place { url, folder, index } => store.place_bookmark(&url, folder, index)?,
            BookmarkCommand::Remove { url } => store.remove_bookmark(&url)?,
            BookmarkCommand::AddFolder { name, parent } => store.add_folder(&name, parent)?,
            BookmarkCommand::ChangeFolder { id, name, parent } => store.change_folder(id, &name, parent)?,
            BookmarkCommand::RemoveFolder { id } => {
                let count = store.count_in_folder(id)?;
                let question = tr!(
                    "Törlöd a mappát a benne lévő könyvjelzőkkel együtt?\n\nKönyvjelzők száma: {count}",
                    "Delete the folder with the bookmarks in it?\n\nNumber of bookmarks: {count}"
                );
                if count > 0 && !self.confirm(&question) {
                    return Ok(());
                }
                store.remove_folder(id)?;
            }
        }
        self.send_bookmarks()
    }

    fn send_bookmarks(&self) -> Result<()> {
        if self.extra_bar == Some(ExtraBar::Bookmarks) {
            let lists = serde_json::to_string(&self.common.store.bookmarks()?)?;
            self.ui.evaluate_script(&format!("window.showBookmarks?.(...{lists})"))?;
        }
        Ok(())
    }

    fn save_later(&mut self, id: TabId) -> Result<()> {
        let Some(tab) = self.tabs.get(id).filter(|tab| store::is_web(&tab.url)) else { return Ok(()) };
        self.common.store.save_later(&tab.url, &tab.title)?;
        if self.tabs.iter().count() == 1 {
            self.open_tab(BLANK)?; // closing the last tab would close the window
        }
        self.close_tabs(&[id])
    }

    fn close_tabs(&mut self, ids: &[TabId]) -> Result<()> {
        for &id in ids {
            if let Some(tab) = self.tabs.get(id)
                && tab.url != BLANK
            {
                self.common.closed.borrow_mut().push((tab.url.clone(), tab.title.clone()));
            }
            self.common.report.borrow_mut().new_page(id);
            self.tabs.close(id);
        }
        self.sync()?; // show the neighbour before the old page disappears
        for id in ids {
            if let Some(view) = self.views.remove(id) {
                self.common.downloads.borrow_mut().keep(*id, view)?;
            }
        }
        self.senders.retain(|id, _| !ids.contains(id));
        if self.overview { Ok(()) } else { self.focus_page() }
    }

    fn show_active(&mut self) -> Result<()> {
        self.set_overview(false)?;
        self.sync()?;
        self.focus_page()
    }

    fn set_overview(&mut self, open: bool) -> Result<()> {
        let page = self.extra_bar.is_some_and(ExtraBar::is_page);
        if page {
            self.extra_bar = None;
        }
        if open == self.overview {
            return if page { self.layout() } else { Ok(()) };
        }
        self.overview = open;
        for id in self.shown.iter().filter(|_| open) {
            self.take_shot(*id)?;
        }
        self.layout()
    }

    /// Asks for a picture of a visible page. It never touches the disk. Returns whether it will come.
    fn take_shot(&self, id: TabId) -> Result<bool> {
        let (Some(view), Some(tab)) = (self.views.get(&id), self.tabs.get(id)) else { return Ok(false) };
        if tab.url == BLANK {
            return Ok(false);
        }
        let proxy = self.proxy.clone();
        // SAFETY: no preconditions. `view` is alive and we are on its thread.
        unsafe {
            let picture = SHCreateMemStream(None).ok_or("no memory for a picture")?;
            let stream = picture.clone();
            let done = CapturePreviewCompletedHandler::create(Box::new(move |result| {
                let shot = result.and_then(|()| stream.Seek(0, STREAM_SEEK_SET, None));
                let shot = shot.ok().and_then(|()| data_address(&stream, "jpeg", MAX_SHOT));
                post(&proxy, UserEvent::Shot(id, shot));
                Ok(())
            }));
            let format = COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_JPEG;
            view.webview().CapturePreview(format, &picture, &done)?;
        }
        Ok(true)
    }

    fn apply_zoom(&self, view: &WebView, page: &str) -> Result<()> {
        Ok(view.zoom(self.common.sites.borrow().zoom(page))?)
    }

    /// For every page but the one that the user has just zoomed.
    fn apply_zooms(&self, but: Option<TabId>) -> Result<()> {
        let views = self.views.iter().filter(|(id, _)| Some(**id) != but);
        views.map(|(_, view)| view).try_for_each(|view| self.apply_zoom(view, &view.url()?))
    }

    /// Hides what the lists name for this site. General rules follow as `names.js` reports.
    fn hide_ads(&self, id: TabId) -> Result<()> {
        let Some(view) = self.views.get(&id) else { return Ok(()) };
        let page = view.url()?;
        if self.common.hidden.borrow().count(&page) > 0 {
            set_hidden(view, &self.common.hidden.borrow().css(&page))?;
        }
        add_css(view, &self.common.blocker.site_css(&page))
    }

    fn set_youtube_scripts(&self) -> Result<()> {
        self.views.iter().try_for_each(|(id, view)| self.set_youtube_script(*id, view))
    }

    /// Puts `youtube.js` into every page that `view` loads from now on, in place of the last one.
    fn set_youtube_script(&self, id: TabId, view: &WebView) -> Result<()> {
        let webview = view.webview();
        let old = self.common.youtube_scripts.borrow_mut().remove(&id);
        let scripts = self.common.youtube_scripts.clone();
        let added =
            AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(move |result, script| {
                result?;
                scripts.borrow_mut().insert(id, script);
                Ok(())
            }));
        // SAFETY: the webview is live, we are on its thread, and the strings outlive the calls.
        unsafe {
            if let Some(old) = old {
                webview.RemoveScriptToExecuteOnDocumentCreated(&HSTRING::from(old))?;
            }
            webview.AddScriptToExecuteOnDocumentCreated(
                &HSTRING::from(self.common.blocker.youtube_script()),
                &added,
            )?;
        }
        Ok(())
    }

    /// Returns the notice to show in the password bar.
    fn password_command(&mut self, command: PasswordCommand) -> Result<String> {
        let file = &self.common.password_file;
        let page = self.active_view().map(WebView::url).transpose()?.unwrap_or_default();
        let site_of_page = passwords::site(&page);
        Ok(match command {
            PasswordCommand::Toggle => {
                self.toggle_bar(ExtraBar::Passwords)?;
                String::new()
            }
            PasswordCommand::Save => {
                let proxy = self.proxy.clone();
                if let Some(view) = self.active_view() {
                    view.evaluate_script_with_callback(&login_script(&site_of_page, None)?, move |found| {
                        post(&proxy, UserEvent::LoginRead(page.clone(), found));
                    })?;
                }
                String::new()
            }
            PasswordCommand::Fill { username } => {
                let frame = self.suggested_frame.take();
                let form = frame.as_ref().map_or(&page, |frame| &frame.page);
                let logins = passwords::for_page(passwords::load(file)?, form);
                let login = logins.iter().find(|login| login.username == username);
                if let (Some(login), Some(view)) = (login, self.active_view()) {
                    let script = login_script(&passwords::site(form), Some(login))?;
                    match &frame {
                        Some(frame) => log(frame.run(&script)), // it may be gone by now
                        None => view.evaluate_script(&script)?,
                    }
                    view.focus()?;
                }
                self.end_suggestion()?;
                String::new()
            }
            PasswordCommand::Delete { site, username } => {
                let site = match site {
                    Some(site) => site,
                    None => {
                        let logins = passwords::for_page(passwords::load(file)?, &page);
                        let login = logins.iter().find(|login| login.username == username);
                        login.map(|login| passwords::site(&login.url)).unwrap_or(site_of_page)
                    }
                };
                if !self.confirm(&tr!(
                    "Törlöd ezt a mentett jelszót?\n\n{site}\n{username}",
                    "Delete this saved password?\n\n{site}\n{username}"
                )) {
                    return Ok(String::new());
                }
                passwords::delete(file, &site, &username)?;
                self.list_logins()?;
                tr!("Jelszó törölve.", "Password deleted.")
            }
            PasswordCommand::List => {
                self.list_logins()?;
                self.notice.clone()
            }
            PasswordCommand::Show { site, username } => {
                let logins = passwords::load(file)?;
                let login = logins.iter().find(|l| passwords::site(&l.url) == site && l.username == username);
                if let Some(login) = login {
                    let message = serde_json::to_string(&(&site, &username, &login.password))?;
                    self.ui.evaluate_script(&format!("window.showPassword?.(...{message})"))?;
                }
                String::new()
            }
            PasswordCommand::Export => {
                let warning = tr!(
                    "Az exportált fájlban minden jelszavad titkosítás nélkül, olvashatóan lesz benne.\n\n\
                     Használat után töröld. Folytatod?",
                    "The exported file will hold all your passwords unencrypted, for anyone to read.\n\n\
                     Delete it after use. Continue?"
                );
                if !self.confirm(&warning) {
                    return Ok(String::new());
                }
                let Some(csv) = self.pick_file(Some(&tr!("jelszavak.csv", "passwords.csv")), CSV) else {
                    return Ok(String::new());
                };
                tr!("{} jelszó exportálva.", "Passwords exported: {}.", passwords::export(file, &csv)?)
            }
            PasswordCommand::Import => {
                let Some(csv) = self.pick_file(None, CSV) else { return Ok(String::new()) };
                let (added, skipped) = passwords::import(file, &csv)?;
                self.list_logins()?;
                tr!(
                    "{added} új jelszó, {skipped} kihagyva. A CSV fájlt most már töröld.",
                    "New passwords: {added}, skipped: {skipped}. Now delete the CSV file."
                )
            }
        })
    }

    fn list_logins(&self) -> Result<()> {
        let logins = passwords::load(&self.common.password_file)?;
        let list: Vec<_> =
            logins.iter().map(|login| (passwords::site(&login.url), &login.username)).collect();
        let list = serde_json::to_string(&list)?;
        Ok(self.ui.evaluate_script(&format!("window.showLogins?.({list})"))?)
    }

    /// Opens the password bar on a page with a login form, if a login is saved for it. Filling it
    /// in takes a click, so a page can never collect passwords by itself.
    fn suggest_login(&mut self, id: TabId, page: &str, frame: Option<LoginFrame>) -> Result<()> {
        let shown = self.tabs.active().is_some_and(|tab| tab.id == id);
        if !shown || self.extra_bar.is_some() || self.is_covered() || !page.starts_with("http") {
            return Ok(());
        }
        if passwords::for_page(passwords::load(&self.common.password_file)?, page).is_empty() {
            return Ok(());
        }
        self.notice.clear();
        self.extra_bar = Some(ExtraBar::Passwords);
        self.suggested = Some(id);
        self.suggested_frame = frame;
        self.layout()
    }

    fn end_suggestion(&mut self) -> Result<()> {
        self.suggested_frame = None;
        if self.suggested.take().is_none() || self.extra_bar != Some(ExtraBar::Passwords) {
            return Ok(());
        }
        self.extra_bar = None;
        self.layout()
    }

    /// Asks whether to keep a login that was just used, unless it is stored already.
    fn offer_login(&mut self, id: TabId, page: &str, said: &str, frame: Option<LoginFrame>) -> Result<()> {
        #[derive(Deserialize)]
        struct Said {
            #[serde(default)]
            form: bool,
            login: Option<(String, String)>,
        }
        // Any page can say these, but only about itself, and the user decides.
        let Ok(Said { form, login }) = serde_json::from_str(said) else {
            return Ok(()); // the error could quote a password
        };
        if form {
            return self.suggest_login(id, page, frame);
        }
        let Some((mut username, password)) = login else { return Ok(()) };
        let site = passwords::site(page);
        let shown = self.tabs.active().is_some_and(|tab| tab.id == id);
        if self.common.private || !shown || password.is_empty() || username.len() + password.len() > 2000 {
            return Ok(());
        }
        if !page.starts_with("http") || !self.common.sites.borrow().may_offer(&site) {
            return Ok(());
        }
        let here = passwords::for_page(passwords::load(&self.common.password_file)?, page);
        // Some sites ask for the name on a page of its own.
        if let ([only], true) = (here.as_slice(), username.is_empty()) {
            username.clone_from(&only.username);
        }
        let known = here.iter().find(|login| login.username == username);
        if known.is_some_and(|login| login.password == password) {
            return Ok(());
        }
        let known = known.is_some();
        self.suggested = None;
        self.suggested_frame = None;
        self.extra_bar = Some(ExtraBar::Offer);
        self.offer = Some((new_login(page, username, password)?, known));
        self.stop_picking()?;
        self.layout()
    }

    fn answer_offer(&mut self, answer: OfferAnswer) -> Result<()> {
        let Some((login, _)) = self.offer.take() else { return Ok(()) };
        self.extra_bar = None;
        self.layout()?;
        match answer {
            OfferAnswer::Save => {
                if let Err(error) = passwords::save(&self.common.password_file, login) {
                    self.inform(&tr!(
                        "A jelszót nem tudtam elmenteni.\n\n{error}",
                        "The password could not be saved.\n\n{error}"
                    ));
                }
            }
            OfferAnswer::NotNow => {}
            OfferAnswer::Never => self.common.sites.borrow_mut().never_offer(login.url)?,
        }
        Ok(())
    }

    fn save_login(&self, url: String, found: &str) -> Result<String> {
        let Some((username, password)) = serde_json::from_str::<Option<(String, String)>>(found)? else {
            return Ok(tr!(
                "Nem találtam kitöltött jelszómezőt ezen az oldalon.",
                "There is no filled-in password on this page."
            ));
        };
        passwords::save(&self.common.password_file, new_login(&url, username, password)?)?;
        Ok(tr!("Jelszó mentve.", "Password saved."))
    }

    fn hwnd(&self) -> HWND {
        HWND(self.window.hwnd() as *mut _)
    }

    /// Fetches the new version; `Windows` puts it in place.
    fn update(&mut self) -> Result<()> {
        let Some(version) = self.common.update.clone().filter(|_| !self.common.updating) else {
            return Ok(());
        };
        if !install::is_installed() {
            return self.open_tab(update::PAGE);
        }
        let question = tr!(
            "Telepíted a Moray {version} változatát?\n\n\
             Letöltés után a Moray újraindul, és a lapjaid visszajönnek. Amit egy oldalon beírtál, \
             de még nem küldtél el, elveszhet.",
            "Install Moray {version}?\n\n\
             After the download Moray restarts, and your tabs come back. What you have typed on a page \
             and not sent yet may be lost."
        );
        if message(Some(self.hwnd()), &question, MB_YESNO | MB_ICONQUESTION) == IDYES {
            self.common.updating = true;
            let (proxy, dir) = (self.proxy.clone(), data_dir()?.join("update"));
            std::thread::spawn(move || {
                let setup = update::fetch(&version, &dir).inspect_err(|error| eprintln!("update: {error}"));
                post(&proxy, UserEvent::Updated(setup.ok()));
            });
        }
        Ok(())
    }

    fn confirm(&self, text: &str) -> bool {
        message(Some(self.hwnd()), text, MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2) == IDYES
    }

    fn inform(&self, text: &str) {
        message(Some(self.hwnd()), text, MB_ICONINFORMATION);
    }

    fn save_picture(&self, title: &str, picture: Option<(Vec<u8>, bool)>) {
        let Some((png, cut)) = picture else {
            return self.inform(&tr!(
                "Erről az oldalról nem sikerült képet készíteni.",
                "No picture could be made of this page."
            ));
        };
        let Some(file) = self.pick_file(Some(&format!("{}.png", file_name(title))), PNG) else { return };
        if let Err(error) = std::fs::write(&file, png) {
            self.inform(&tr!(
                "A képet nem tudtam elmenteni.\n\n{error}",
                "The picture could not be saved.\n\n{error}"
            ));
        } else if cut {
            self.inform(&tr!(
                "Az oldal túl hosszú egyetlen képhez, ezért az alja lemaradt róla.",
                "The page is too long for one picture, so its end is missing."
            ));
        }
    }

    /// Windows' own file dialog, for saving if there is a `name` to offer; `None` when the user cancels.
    fn pick_file(&self, name: Option<&str>, (filter, extension): (PCWSTR, PCWSTR)) -> Option<PathBuf> {
        let mut path = [0u16; 4096];
        let units = name.unwrap_or_default().encode_utf16();
        path.iter_mut().zip(units).for_each(|(slot, unit)| *slot = unit);
        let mut dialog = OPENFILENAMEW {
            lStructSize: size_of::<OPENFILENAMEW>() as u32,
            hwndOwner: self.hwnd(),
            lpstrFilter: filter,
            lpstrDefExt: extension,
            lpstrFile: PWSTR(path.as_mut_ptr()),
            nMaxFile: path.len() as u32,
            Flags: OFN_NOCHANGEDIR | OFN_OVERWRITEPROMPT | OFN_FILEMUSTEXIST,
            ..Default::default()
        };
        // SAFETY: every pointer in `dialog` outlives the call; `nMaxFile` bounds the write.
        let picked = unsafe {
            if name.is_some() { GetSaveFileNameW(&mut dialog) } else { GetOpenFileNameW(&mut dialog) }
        };
        let end = path.iter().position(|&unit| unit == 0)?;
        picked.as_bool().then(|| std::ffi::OsString::from_wide(&path[..end]).into())
    }

    /// Runs now and then: puts background tabs to sleep, later releases them.
    fn rest_tabs(&mut self) -> Result<()> {
        self.save_report();
        if self.common.session_lock.is_some() {
            log(self.look_at_pages());
        }
        let now = Instant::now();
        let limits = self.common.settings.limits(strain::is_strained());
        let steps: Vec<_> = self.tabs.iter().map(|tab| (tab.id, tab.next_step(now, limits))).collect();
        let active = self.tabs.active().map(|tab| tab.id);
        for (id, step) in steps {
            // The active tab only sleeps, so a minimised window comes back at once.
            let keep = step == Step::Release && Some(id) == active;
            if step == Step::Wait || keep || self.is_busy(id)? {
                continue;
            }
            let Some(view) = self.views.get(&id) else { continue };
            if step == Step::Lean {
                set_lean(view, true)?;
                if let Some(tab) = self.tabs.get_mut(id) {
                    tab.lean = true;
                }
                continue;
            }
            if step == Step::Sleep {
                // A sleeping page cannot answer, so ask first; `suspend` follows.
                let proxy = self.proxy.clone();
                view.evaluate_script_with_callback(BEFORE_REST, move |said| {
                    if let Some((typed, scroll)) = before_rest(&said) {
                        post(&proxy, UserEvent::Rest(id, typed, scroll));
                    }
                })?;
                continue;
            }
            let mut suspended = BOOL::default();
            // SAFETY: the out-pointer is a valid local and `view` is alive.
            unsafe { view.webview().cast::<ICoreWebView2_3>()?.IsSuspended(&mut suspended)? };
            if suspended.as_bool() {
                self.release(id);
            } else if let Some(tab) = self.tabs.get_mut(id) {
                tab.rest = Rest::Awake; // something woke it, so it has to sleep again first
            }
        }
        self.render()
    }

    /// Playing sound or downloading.
    fn is_busy(&self, id: TabId) -> Result<bool> {
        let Some(view) = self.views.get(&id) else { return Ok(false) };
        let mut playing = BOOL::default();
        // SAFETY: the out-pointer is a valid local and `view` is alive.
        unsafe { view.webview().cast::<ICoreWebView2_8>()?.IsDocumentPlayingAudio(&mut playing)? };
        Ok(playing.as_bool() || self.common.downloads.borrow().need(id))
    }

    fn suspend(&mut self, id: TabId, typed: bool, scroll: f64) -> Result<()> {
        let (Some(view), Some(tab)) = (self.views.get(&id), self.tabs.get_mut(id)) else { return Ok(()) };
        if tab.hidden_since.is_none() {
            return Ok(()); // shown again in the meantime
        }
        (tab.typed, tab.scroll) = (typed, scroll);
        view.set_visible(false)?; // a visible page cannot sleep; this one may still wait for its picture
        let proxy = self.proxy.clone();
        let done = TrySuspendCompletedHandler::create(Box::new(move |result, suspended| {
            post(&proxy, UserEvent::Asleep(id, result.is_ok() && suspended));
            Ok(())
        }));
        // SAFETY: `view` is alive and we are on its thread.
        unsafe { view.webview().cast::<ICoreWebView2_3>()?.TrySuspend(&done)? };
        Ok(())
    }

    fn resized(&mut self) -> Result<()> {
        self.layout()?;
        let (minimised, maximised) = (self.window.is_minimized(), self.window.is_maximized());
        if (minimised, maximised) != (self.minimised, self.maximised) {
            (self.minimised, self.maximised) = (minimised, maximised);
            self.sync()?;
        }
        Ok(())
    }

    /// Brings the window in line with `tabs`.
    fn sync(&mut self) -> Result<()> {
        if self.split.as_ref().is_some_and(|split| split.pair.iter().any(|id| self.tabs.get(*id).is_none())) {
            self.split = None;
        }
        let film = self.tabs.active().is_some_and(|tab| tab.fullscreen);
        let fullscreen = film || self.bare;
        if fullscreen != self.fullscreen {
            self.fullscreen = fullscreen;
            self.window.set_fullscreen(fullscreen.then_some(Fullscreen::Borderless(None)));
        }
        if (self.bare, film) != self.laid_out {
            self.laid_out = (self.bare, film);
            self.ui.set_visible(!film)?;
            self.layout()?;
        }
        let front = self.tabs.active().map(|tab| tab.id).filter(|_| !self.minimised);
        let panes = self.panes();
        if front != self.front || panes != self.shown {
            self.stop_picking()?;
        }
        if panes != self.shown {
            for id in &panes {
                let Some(tab) = self.tabs.get_mut(*id) else { continue };
                (tab.rest, tab.hidden_since, tab.typed) = (Rest::Awake, None, false);
                let was_lean = std::mem::take(&mut tab.lean);
                let url = tab.url.clone();
                if let Some(view) = self.views.get(id) {
                    tab.scroll = 0.0; // it is still there by itself
                    if was_lean {
                        set_lean(view, false)?;
                    }
                } else {
                    let view = self.build_view(*id, &url)?;
                    self.views.insert(*id, view);
                }
            }
            let before = std::mem::replace(&mut self.shown, panes);
            self.place_pages()?;
            for view in self.shown.iter().filter_map(|id| self.views.get(id)) {
                view.set_visible(true)?;
                raise(view)?;
            }
            self.layout()?;
            for id in before.into_iter().filter(|id| !self.shown.contains(id)) {
                // The new page already covers the old one, which can stay for its picture.
                let stays = !self.shown.is_empty() && self.take_shot(id).unwrap_or(false);
                if let (Some(old), false) = (self.views.get(&id), stays) {
                    old.set_visible(false)?;
                }
                if let Some(old) = self.tabs.get_mut(id) {
                    old.hidden_since = Some(Instant::now());
                }
            }
        }
        // It belongs to the page below it. While minimised there is no front page, but it stays.
        let left = self.front.is_some() && front.is_some() && front != self.front;
        if self.quick.is_some() && (left || self.overview || self.extra_bar.is_some_and(ExtraBar::is_page)) {
            self.close_quick()?;
        }
        if front != self.front {
            self.front = front;
            self.end_suggestion()?;
            if self.extra_bar == Some(ExtraBar::Shield) {
                self.layout()?; // this page has a list of its own
            }
        }
        let start = self.tabs.active().is_some_and(|tab| tab.url == BLANK);
        if start != self.start {
            self.start = start;
            self.layout()?;
        }
        log(self.save_session());
        self.render()
    }

    fn render(&self) -> Result<()> {
        let view = self.active_view();
        let url = view.map(WebView::url).transpose()?.unwrap_or_default();
        let passwords = (self.extra_bar == Some(ExtraBar::Passwords)).then(|| {
            // A damaged file already reports its error on every action.
            let logins = passwords::load(&self.common.password_file).unwrap_or_default();
            let frame = self.suggested_frame.as_ref().map(|frame| frame.page.as_str());
            let here = passwords::for_page(logins, frame.unwrap_or(&url)).into_iter();
            PasswordBar {
                suggested: self.suggested.is_some(),
                site: frame.and_then(block::host),
                usernames: here.map(|login| login.username).collect(),
                notice: &self.notice,
            }
        });
        let state = UiState {
            layout: self.common.settings.layout,
            wide_side: self.common.settings.wide_side,
            start: if self.start { Some(self.start_page()?) } else { None },
            overview: self.overview,
            history: self.extra_bar == Some(ExtraBar::History),
            bookmarks: self.extra_bar == Some(ExtraBar::Bookmarks),
            marks: self.extra_bar == Some(ExtraBar::Marks),
            passwords,
            offer: self.offer.as_ref().map(|(login, known)| UiOffer {
                site: &login.name,
                username: &login.username,
                known: *known,
            }),
            settings: (self.extra_bar == Some(ExtraBar::Settings)).then_some(self.common.settings),
            about: (self.extra_bar == Some(ExtraBar::Settings)).then(|| About {
                version: env!("CARGO_PKG_VERSION"),
                engine: ENGINE.get_or_init(|| wry::webview_version().unwrap_or_default()),
                windows: install::windows_build(),
                folder: downloads::folder(&self.ui).unwrap_or_default(),
                notice: &self.notice,
            }),
            memory: self.extra_bar == Some(ExtraBar::Memory),
            media: self.extra_bar == Some(ExtraBar::Media),
            downloads: self.extra_bar == Some(ExtraBar::Downloads),
            shield: (self.extra_bar == Some(ExtraBar::Shield)).then(|| self.stopped_here()),
            watch: match self.extra_bar {
                Some(ExtraBar::Watch) => Some(WatchBar {
                    picking: self.picking.is_some(),
                    watched: self.common.store.watched()?.iter().any(|watch| watch.url == url),
                }),
                _ => None,
            },
            changed: match self.extra_bar {
                Some(ExtraBar::Changed) => {
                    self.common.store.watched()?.into_iter().find(|watch| watch.old.is_some())
                }
                _ => None,
            },
            hiding: (self.extra_bar == Some(ExtraBar::Hiding)).then(|| HidingBar {
                count: self.common.hidden.borrow().count(&url),
                picking: self.picking.is_some(),
            }),
            update: self.common.update.as_deref(),
            updating: self.common.updating,
            blocking: self.common.blocker.is_on(&url),
            private: self.common.private,
            app: self.common.app,
            maximised: self.maximised,
            bare: self.bare,
            palette: self.palette,
            quick: self.quick.as_ref().map(|tab| UiQuick { title: &tab.title, url: &tab.url }),
            bookmarked: self.common.store.is_bookmarked(&url)?,
            tabs: self
                .tabs
                .iter()
                .map(|tab| UiTab {
                    id: tab.id,
                    title: &tab.title,
                    url: if self.overview || self.palette { &tab.url } else { "" },
                    loading: tab.loading,
                    rest: tab.rest,
                    pinned: tab.pinned,
                    group: &tab.group,
                    playing: tab.playing,
                    muted: tab.muted,
                    media: tab.has_media().then(|| (tab.held.unwrap_or(!tab.playing), &tab.media)),
                })
                .collect(),
            active: self.tabs.active().map(|tab| tab.id),
            group: self.tabs.group(),
            split: self.split.as_ref().map(|split| UiSplit {
                pair: split.pair,
                share: split.share,
                open: self.shown.len() == 2,
            }),
            // A private window always looks like one.
            colour: self
                .tabs
                .active()
                .filter(|_| self.common.settings.tint && !self.common.private && !self.is_covered())
                .and_then(|tab| tab.colour),
            url: if url == BLANK { String::new() } else { url },
            can_back: view.map(WebView::can_go_back).transpose()?.unwrap_or(false),
            can_forward: view.map(WebView::can_go_forward).transpose()?.unwrap_or(false),
        };
        // JSON is valid JavaScript, so page titles cannot break out of it.
        let script = format!("window.render?.({})", serde_json::to_string(&state)?);
        Ok(self.ui.evaluate_script(&script)?)
    }

    fn start_page(&self) -> Result<StartPage> {
        let mut recent = self.common.store.find("")?;
        recent.retain(|page| !page.bookmark);
        recent.truncate(START_ROWS);
        let mut closed: Vec<(String, String)> = Vec::new();
        for tab in self.common.closed.borrow().iter().rev() {
            if closed.len() < START_CLOSED && !closed.iter().any(|(url, _)| *url == tab.0) {
                closed.push(tab.clone());
            }
        }
        let favourites = self.common.store.favourites(START_FAVOURITES)?;
        self.save_report();
        let mut report = report::summary(&self.common.store.blocked()?);
        report.owners.truncate(START_REPORT_ROWS);
        Ok(StartPage {
            parts: self.common.settings.start,
            favourites,
            later: self.common.store.later()?,
            watched: self.common.store.watched()?,
            closed,
            recent,
            report,
        })
    }

    fn stopped_here(&self) -> Summary {
        self.tabs.active().map(|tab| self.common.report.borrow().page(tab.id)).unwrap_or_default()
    }

    /// A private window forgets its numbers.
    fn save_report(&self) {
        let counts = self.common.report.borrow_mut().take_unsaved();
        if !self.common.private && !counts.is_empty() {
            log(self.common.store.add_blocked(&counts));
        }
    }

    fn layout(&self) -> Result<()> {
        let size = self.window.inner_size();
        if size.width == 0 || size.height == 0 {
            return Ok(()); // minimised
        }
        // Our own view lies behind two pages, so that the line between them can be dragged.
        let behind = self.is_behind();
        if behind && !self.is_covered() {
            for view in self.shown.iter().filter_map(|id| self.views.get(id)) {
                raise(view)?;
            }
        }
        self.ui.set_bounds(Rect {
            position: PhysicalPosition::new(0, 0).into(),
            size: PhysicalSize::new(
                size.width,
                if self.is_covered() || behind || self.floats() || self.side() > 0.0 && !self.is_hidden() {
                    size.height
                } else if self.is_hidden() {
                    self.scaled(EDGE)
                } else {
                    self.ui_height() + self.scaled(self.rows as f64 * ROW_HEIGHT)
                },
            )
            .into(),
        })?;
        // Over the page only the bar and the column of tabs may show.
        if self.side() > 0.0 && !self.floats() {
            if behind || self.is_hidden() { shape(&self.ui, &[])? } else { self.cut_out(None)? }
        }
        self.raise_cover()?;
        self.place_pages()
    }

    /// The start page, the overview and pages such as the settings fill the window.
    fn is_covered(&self) -> bool {
        self.start || self.overview || self.extra_bar.is_some_and(ExtraBar::is_page)
    }

    /// A part of our view lies over the page.
    fn floats(&self) -> bool {
        self.palette || self.quick.is_some()
    }

    /// Two pages leave a gap between them, where our view shows. So does the page beside a column of tabs.
    fn is_behind(&self) -> bool {
        let apart = self.shown.len() == 2 && (!self.bare || self.is_hidden());
        self.rows == 0 && !self.floats() && (apart || self.side() > 0.0 && !self.bare)
    }

    /// The width of the column of tabs.
    fn side(&self) -> f64 {
        let settings = &self.common.settings;
        match settings.layout {
            Layout::Vertical if self.common.app => 0.0,
            Layout::Vertical if settings.wide_side => WIDE_SIDE_WIDTH,
            Layout::Vertical => SIDE_WIDTH,
            Layout::Separate | Layout::Compact => 0.0,
        }
    }

    /// Only a thin line is left of our bar, which notices the mouse.
    fn is_hidden(&self) -> bool {
        self.bare && !self.peek && self.rows == 0 && self.extra_bar.is_none() && !self.is_covered()
    }

    /// These and the list of suggestions cover the page instead of pushing it down.
    fn raise_cover(&self) -> Result<()> {
        let above = self.floats() || self.rows > 0 || self.is_covered() || self.bare && !self.is_behind();
        if above { raise(&self.ui) } else { Ok(()) }
    }

    fn page_bounds(&self) -> Rect {
        let size = self.window.inner_size();
        let (left, top) = if self.fullscreen { (0, 0) } else { (self.scaled(self.side()), self.ui_height()) };
        Rect {
            position: PhysicalPosition::new(left, top).into(),
            size: PhysicalSize::new(size.width.saturating_sub(left), size.height.saturating_sub(top)).into(),
        }
    }

    fn ui_height(&self) -> u32 {
        let extra = match self.extra_bar {
            None => 0.0,
            Some(bar) if bar.is_page() => 0.0,
            Some(ExtraBar::Memory) => (self.tabs.iter().count().min(MEMORY_ROWS) + 1) as f64 * ROW_HEIGHT,
            Some(ExtraBar::Shield) => {
                (self.stopped_here().owners.len().min(SHIELD_ROWS) + 1) as f64 * ROW_HEIGHT
            }
            Some(ExtraBar::Media) => {
                let count = self.tabs.iter().filter(|tab| tab.has_media()).count();
                (count.min(MEMORY_ROWS) + 1) as f64 * ROW_HEIGHT
            }
            Some(ExtraBar::Downloads) => {
                (self.common.downloads.borrow().len().min(DOWNLOAD_ROWS) + 1) as f64 * ROW_HEIGHT
            }
            Some(_) => EXTRA_BAR_HEIGHT,
        };
        self.scaled(self.bars_height() + extra)
    }

    fn bars_height(&self) -> f64 {
        match self.common.settings.layout {
            _ if self.common.app => STRIP_HEIGHT,
            Layout::Separate => UI_HEIGHT,
            Layout::Compact | Layout::Vertical => COMPACT_HEIGHT,
        }
    }

    fn scaled(&self, height: f64) -> u32 {
        (height * self.window.scale_factor()).round() as u32
    }

    fn active_view(&self) -> Option<&WebView> {
        self.views.get(&self.tabs.active()?.id)
    }

    fn focus_address(&self) -> Result<()> {
        self.ui.focus()?;
        Ok(self.ui.evaluate_script("window.focusAddress?.()")?)
    }

    fn focus_page(&self) -> Result<()> {
        let quick = self.quick.as_ref().and_then(|tab| self.views.get(&tab.id));
        Ok(quick.or(self.active_view()).map_or(Ok(()), WebView::focus)?)
    }

    /// The one that was shown last, of those in the strip.
    fn previous_tab(&self) -> Option<TabId> {
        let active = self.tabs.active()?.id;
        let others = self.tabs.iter().filter(|tab| tab.id != active && tab.url != BLANK);
        let near = others.filter(|tab| tab.pinned || tab.group == self.tabs.group());
        Some(near.max_by_key(|tab| tab.hidden_since)?.id)
    }

    fn split_with(&mut self, id: TabId) {
        let Some(active) = self.tabs.active().map(|tab| tab.id) else { return };
        let other = if id == active { self.previous_tab() } else { Some(id) };
        if let Some(other) = other {
            self.split = Some(Split { pair: [active, other], share: 0.5 });
        }
    }

    /// The tabs to show now. The start page and a page in full screen stand alone.
    fn panes(&self) -> Vec<TabId> {
        let Some(active) = self.tabs.active().filter(|_| !self.minimised) else { return Vec::new() };
        let is_page = |id| self.tabs.get(id).is_some_and(|tab| tab.url != BLANK);
        match &self.split {
            Some(split)
                if split.pair.contains(&active.id)
                    && !active.fullscreen
                    && split.pair.into_iter().all(is_page) =>
            {
                split.pair.to_vec()
            }
            _ => vec![active.id],
        }
    }

    fn place_pages(&self) -> Result<()> {
        let whole = self.page_bounds();
        let [left, right] = match &self.split {
            Some(split) if self.shown.len() == 2 => {
                let (at, size) = (whole.position.to_physical::<u32>(1.0), whole.size.to_physical::<u32>(1.0));
                let (gap, mark) = (self.scaled(SPLIT_GAP), self.scaled(SPLIT_MARK));
                let height = size.height.saturating_sub(mark);
                let free = size.width.saturating_sub(gap);
                let first = (f64::from(free) * split.share).round() as u32;
                [(0, first), (first + gap, free - first)].map(|(x, width)| Rect {
                    position: PhysicalPosition::new(at.x + x, at.y + mark).into(),
                    size: PhysicalSize::new(width, height).into(),
                })
            }
            _ => [whole, whole],
        };
        for (id, bounds) in self.shown.iter().zip([left, right]) {
            if let Some(view) = self.views.get(id) {
                view.set_bounds(bounds)?;
            }
        }
        Ok(())
    }

    /// WebView2 places its own menus and tooltips by the last position it was told.
    fn notify_moved(&self) -> Result<()> {
        for view in self.shown.iter().filter_map(|id| self.views.get(id)).chain([&self.ui]) {
            // SAFETY: the controller is alive as long as `view`, on this thread.
            unsafe { view.controller().NotifyParentWindowPositionChanged()? };
        }
        Ok(())
    }
}

/// Next to grey pages our own colours look better.
fn is_colourful(colour: &[u8; 3]) -> bool {
    let [red, green, blue] = *colour;
    red.max(green).max(blue) - red.min(green).min(blue) >= 24
}

/// The filter and the usual ending in a file dialog.
const CSV: (PCWSTR, PCWSTR) = (w!("CSV\0*.csv\0"), w!("csv"));
const PACKAGE: (PCWSTR, PCWSTR) = (w!("*.zip;*.crx\0*.zip;*.crx\0"), PCWSTR::null());
const ANY_FILE: (PCWSTR, PCWSTR) = (w!("*.*\0*.*\0"), PCWSTR::null());
const BACKUP: (PCWSTR, PCWSTR) = (w!("Moray\0*.moray\0"), w!("moray"));
const PNG: (PCWSTR, PCWSTR) = (w!("PNG\0*.png\0"), w!("png"));

/// Turns a page's title into something Windows takes as the name of a file.
fn file_name(title: &str) -> String {
    let name: String =
        title.chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { ' ' } else { c }).collect();
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(80).collect::<String>();
    let name = name.trim_matches(['.', ' ']);
    if name.is_empty() { "Moray".into() } else { name.into() }
}

/// Characters that could make a name look like another one.
fn is_invisible(c: char) -> bool {
    matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}')
}

/// A lean page drops what it can load or compute again, but goes on running.
fn set_lean(view: &WebView, lean: bool) -> Result<()> {
    let level = if lean {
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
    } else {
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
    };
    // SAFETY: `view` is alive and we are on its thread.
    unsafe { view.webview().cast::<ICoreWebView2_19>()?.SetMemoryUsageTargetLevel(level)? };
    Ok(())
}

/// Calls a method of the engine's DevTools protocol; `None` means that it failed.
fn devtools(
    webview: &ICoreWebView2,
    method: PCWSTR,
    params: &serde_json::Value,
    done: impl FnOnce(Option<serde_json::Value>) + 'static,
) -> windows::core::Result<()> {
    let handler = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(
        move |result: windows::core::Result<()>, answer: String| {
            done(result.ok().and_then(|()| serde_json::from_str(&answer).ok()));
            Ok(())
        },
    ));
    // SAFETY: the webview is live, we are on its thread, and the strings outlive the call.
    unsafe { webview.CallDevToolsProtocolMethod(method, &HSTRING::from(params.to_string()), &handler) }
}

/// Deletes the cookies and stored data of the page's site. `Forgotten` tells when.
// ponytail: only this address and those with a cookie; another part of the site that stored something
// without one keeps it until the user does this there.
fn forget_site(ui: &ICoreWebView2, page: &str, proxy: Sender) -> Result<()> {
    let (webview, page) = (ui.clone(), url::Url::parse(page)?);
    let go_on = move |answer: Option<serde_json::Value>| {
        let cookies = answer.as_ref().and_then(|answer| answer["cookies"].as_array());
        let mut origins = BTreeSet::from([page.origin().ascii_serialization()]);
        let mut calls = Vec::new();
        for cookie in cookies.into_iter().flatten() {
            let host = cookie["domain"].as_str().unwrap_or_default().trim_start_matches('.');
            let own = block::same_site(page.as_str(), host);
            // One that another site left within this one.
            let within = cookie["partitionKey"]["topLevelSite"].as_str().and_then(block::host);
            if !own && !within.is_some_and(|top| block::same_site(page.as_str(), &top)) {
                continue;
            }
            if own {
                origins.insert(format!("https://{host}"));
            }
            let mut one = serde_json::Map::new();
            for key in ["name", "domain", "path", "partitionKey"] {
                if let Some(value) = cookie.get(key) {
                    one.insert(key.into(), value.clone());
                }
            }
            calls.push((w!("Network.deleteCookies"), one.into()));
        }
        for origin in origins {
            let what = serde_json::json!({ "origin": origin, "storageTypes": "all" });
            calls.push((w!("Storage.clearDataForOrigin"), what));
        }
        // It cannot be emptied for one site; the others only load their pictures again.
        calls.push((w!("Network.clearBrowserCache"), serde_json::json!({})));
        let state = Rc::new(Cell::new((calls.len(), cookies.is_some())));
        for (method, params) in calls {
            let (state, proxy) = (state.clone(), proxy.clone());
            let count = move |fine: bool| {
                let (left, all) = state.get();
                state.set((left - 1, all && fine));
                if left == 1 {
                    post(&proxy, UserEvent::Forgotten(all && fine));
                }
            };
            let done = count.clone();
            if devtools(&webview, method, &params, move |answer| done(answer.is_some())).is_err() {
                count(false);
            }
        }
    };
    Ok(devtools(ui, w!("Storage.getCookies"), &serde_json::json!({}), go_on)?)
}

/// The answer to `BEFORE_REST`; `None` while a video of the page plays in its small window.
/// A page that says nothing sensible is kept, as if it held typed text.
fn before_rest(said: &str) -> Option<(bool, f64)> {
    let [typed, scroll]: [serde_json::Value; 2] = serde_json::from_str(said).unwrap_or_default();
    (typed != "watching").then(|| (typed != false, scroll.as_f64().unwrap_or_default()))
}

/// Runs a script with the rights of a click, and waits for its promise.
fn ask_page(
    webview: &ICoreWebView2,
    script: &str,
    done: impl FnOnce(Option<serde_json::Value>) + 'static,
) -> windows::core::Result<()> {
    let params = serde_json::json!({
        "expression": script, "userGesture": true, "awaitPromise": true, "returnByValue": true
    });
    devtools(webview, w!("Runtime.evaluate"), &params, |answer| {
        done(answer.and_then(|answer| answer.pointer("/result/value").cloned()));
    })
}

/// The words in the bar of `reader.js`, as JSON.
fn reader_texts() -> Result<String> {
    Ok(serde_json::to_string(&[
        tr!("Kisebb betűk", "Smaller letters"),
        tr!("Nagyobb betűk", "Larger letters"),
        tr!("Talpas betűk", "Letters with serifs"),
        tr!("Talpatlan betűk", "Letters without serifs"),
        tr!("Háttér a téma szerint", "Background of the theme"),
        tr!("Világos háttér", "Light background"),
        tr!("Szépia háttér", "Sepia background"),
        tr!("Sötét háttér", "Dark background"),
        tr!("Bezárás (Esc)", "Close (Esc)"),
    ])?)
}

/// Hands over a PNG, and whether the end of the page is missing.
// ponytail: one picture as large as the engine can draw; longer pages would need stitching.
fn take_whole_page(view: &WebView, done: impl FnOnce(Option<(Vec<u8>, bool)>) + 'static) -> Result<()> {
    let (webview, zoom) = (view.webview(), zoom_of(view)?);
    let script = include_str!("../ui/whole.js").replace("LIMIT", MAX_PICTURE);
    Ok(ask_page(&view.webview(), &script, move |size| {
        let Some(size) = size else { return done(None) };
        // The engine counts without the zoom, the page with it.
        let zoomed = |side: &str| size[side].as_f64().unwrap_or_default() * zoom;
        let params = serde_json::json!({ "captureBeyondViewport": true, "clip": {
            "x": 0, "y": 0, "width": zoomed("width"), "height": zoomed("height"), "scale": 1
        } });
        let cut = size["cut"] == true;
        let asked = devtools(&webview, w!("Page.captureScreenshot"), &params, move |answer| {
            let png = answer.and_then(|answer| BASE64_STANDARD.decode(answer["data"].as_str()?).ok());
            done(png.map(|png| (png, cut)));
        });
        if let Err(error) = asked {
            eprintln!("picture of the page: {error}");
        }
    })?)
}

/// Names travel to the menu too, so they stay on one line and short.
fn group_name(typed: &str) -> String {
    let name: String = typed.split_whitespace().collect::<Vec<_>>().join(" ");
    name.chars().take(30).collect()
}

/// Puts a view above the others in the window.
fn raise(view: &WebView) -> Result<()> {
    let mut window = HWND::default();
    // SAFETY: the out-pointer is a valid local and the controller is alive.
    unsafe {
        view.controller().ParentWindow(&mut window)?;
        SetWindowPos(window, Some(HWND_TOP), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE)?;
    }
    Ok(())
}

/// Shows only these parts of a view, each with the size of its corners; without any, all of it.
fn shape(view: &WebView, parts: &[(RECT, i32)]) -> Result<()> {
    let mut window = HWND::default();
    // SAFETY: the out-pointer is a valid local and the controller is alive. Windows owns the region
    // after `SetWindowRgn`; the others are deleted here.
    unsafe {
        view.controller().ParentWindow(&mut window)?;
        if parts.is_empty() {
            SetWindowRgn(window, None, true);
            return Ok(());
        }
        let all = CreateRectRgn(0, 0, 0, 0);
        for (part, corner) in parts {
            let one = CreateRoundRectRgn(
                part.left,
                part.top,
                part.right + 1,
                part.bottom + 1,
                corner * 2,
                corner * 2,
            );
            CombineRgn(Some(all), Some(all), Some(one), RGN_OR);
            let _ = DeleteObject(one.into());
        }
        SetWindowRgn(window, Some(all), true);
    }
    Ok(())
}

/// `login` fills the page's form; without it the script reads the form.
fn new_login(page: &str, username: String, password: String) -> Result<Login> {
    let name = url::Url::parse(page)?.host_str().unwrap_or_default().to_owned();
    // The address can hold one-time tokens, so keep only the site.
    Ok(Login { name, url: passwords::site(page), username, password, note: String::new() })
}

fn login_script(site: &str, login: Option<&Login>) -> Result<String> {
    let fill = login.map(|login| (&login.username, &login.password));
    let (site, fill) = (serde_json::to_string(site)?, serde_json::to_string(&fill)?);
    Ok(format!("({})({site}, {fill})", include_str!("../ui/login.js")))
}

/// Trouble with the history must not get in the way of browsing.
fn log<E: std::fmt::Display>(result: std::result::Result<(), E>) {
    if let Err(error) = result {
        eprintln!("history: {error}");
    }
}

/// A damaged file is left alone, and this run remembers nothing.
fn open_store(path: &Path) -> Result<Store> {
    Store::open(path).or_else(|error| {
        let text = HSTRING::from(tr!(
            "Az előzmények és könyvjelzők most nem elérhetők, a böngésző nélkülük indul.\n\n{}\n{error}",
            "History and bookmarks are not available now. The browser starts without them.\n\n{}\n{error}",
            path.display()
        ));
        // SAFETY: both strings are null-terminated for the call.
        unsafe { MessageBoxW(None, &text, w!("Moray"), MB_ICONWARNING) };
        Ok(Store::in_memory()?)
    })
}

fn message(owner: Option<HWND>, text: &str, style: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT {
    // SAFETY: both strings are null-terminated, and an owner is a window of this thread.
    unsafe { MessageBoxW(owner, &HSTRING::from(text), w!("Moray"), style) }
}

/// Returns the index of the chosen row, and whether our window has to get the keyboard back.
fn show_menu(
    rows: &[MenuRow],
    at: POINT,
    align: TRACK_POPUP_MENU_FLAGS,
    window: isize,
) -> Result<(Option<usize>, bool)> {
    // SAFETY: the owner and the menu belong to this thread and live until they are destroyed here,
    // the texts outlive the menu, and Windows checks the handle of our window itself.
    unsafe {
        // A menu needs an owner on its own thread. This one is never shown.
        let owner = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            w!("STATIC"),
            None,
            WS_POPUP,
            at.x,
            at.y,
            0,
            0,
            None,
            None,
            None,
            None,
        )?;
        let menu = CreatePopupMenu()?;
        for (index, (text, flags, _)) in rows.iter().enumerate() {
            AppendMenuW(menu, *flags, index + 1, text)?;
        }
        // Windows only keeps a menu open for the window in front.
        let _ = SetForegroundWindow(owner);
        // With the fade-in, a dark menu stays an empty white box until the mouse moves over its rows.
        // Seen on a real screen only: a desktop that is not in front has no animations.
        let flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_NOANIMATION | align;
        let chosen = TrackPopupMenu(menu, flags, at.x, at.y, None, owner, None).0 as usize;
        // Not if a click elsewhere closed the menu: that click says where the keyboard goes.
        let refocus = GetForegroundWindow() == owner;
        if refocus {
            let _ = SetForegroundWindow(HWND(window as *mut _));
        }
        DestroyMenu(menu)?;
        DestroyWindow(owner)?;
        Ok((chosen.checked_sub(1), refocus))
    }
}

fn post(sender: &Sender, event: UserEvent) {
    // Fails only when the event loop has ended, and then nobody needs the event.
    let _ = sender.proxy.send_event((sender.window.clone(), event));
}

/// Windows count from 1 and never share a number.
fn next_window() -> u32 {
    static LAST: AtomicU32 = AtomicU32::new(ANY_WINDOW);
    LAST.fetch_add(1, Ordering::Relaxed) + 1
}

/// Puts a new window where another one was, unless that screen is gone.
fn put(window: WindowBuilder, target: &EventLoopWindowTarget<Posted>, place: Place) -> WindowBuilder {
    let window =
        window.with_inner_size(PhysicalSize::new(place.width, place.height)).with_maximized(place.maximised);
    // The middle of its top, where the mouse can take it.
    let (x, y) = (f64::from(place.x) + f64::from(place.width) / 2.0, f64::from(place.y) + 20.0);
    if target.monitor_from_point(x, y).is_some() {
        window.with_position(PhysicalPosition::new(place.x, place.y))
    } else {
        window
    }
}

fn window_builder(title: &str, icon: Option<Icon>) -> WindowBuilder {
    WindowBuilder::new()
        .with_title(title)
        // The first icon that build.rs puts into the program.
        .with_window_icon(icon.or(Icon::from_resource(1, None).ok()))
        .with_inner_size(LogicalSize::new(1280.0, 860.0))
        .with_min_inner_size(LogicalSize::new(480.0, 320.0))
        .with_decorations(false) // the tab strip is the title bar
}

thread_local! {
    /// One for all views, as the keyboard may move between them.
    static TAPS: RefCell<Taps> = RefCell::default();
}

/// Only for our own view: in place of a page that crashed, the engine shows a note with a button.
fn attach_crashes(ui: &WebView, proxy: &Sender) -> Result<()> {
    let proxy = proxy.clone();
    let handler = ProcessFailedEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else { return Ok(()) };
        let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
        // SAFETY: the out-pointer is a valid local; `args` lives for this call.
        unsafe { args.ProcessFailedKind(&mut kind)? };
        let all = kind == COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED;
        if all || kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED {
            post(&proxy, UserEvent::Crashed { all });
        }
        Ok(())
    }));
    // SAFETY: the webview is live and we are on its thread.
    unsafe { ui.webview().add_ProcessFailed(&handler, &mut 0)? };
    Ok(())
}

/// Keys pressed inside a webview never reach the window, so listen in each one.
fn attach_shortcuts(view: &WebView, proxy: &Sender, id: Option<TabId>) -> Result<()> {
    let proxy = proxy.clone();
    let handler = AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else { return Ok(()) };
        let (mut kind, mut key) = (COREWEBVIEW2_KEY_EVENT_KIND::default(), 0);
        // SAFETY: both out-pointers are valid locals; `args` lives for this call.
        unsafe {
            args.KeyEventKind(&mut kind)?;
            args.VirtualKey(&mut key)?;
        }
        let down = [COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN, COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN]
            .contains(&kind);
        let ctrl = key == u32::from(VK_CONTROL.0);
        if TAPS.with_borrow_mut(|taps| taps.event(ctrl, down, Instant::now())) && keys::catching().is_none() {
            post(&proxy, UserEvent::DoubleCtrl);
        }
        let modifier = [VK_CONTROL.0, VK_SHIFT.0, VK_MENU.0].map(u32::from).contains(&key);
        if let (Some(id), true) = (id, down && key == u32::from(VK_ESCAPE.0)) {
            post(&proxy, UserEvent::Escape(id));
        }
        // Escape is for the interface: it stops waiting.
        if keys::catching().is_some() && down && !modifier && key != u32::from(VK_ESCAPE.0) {
            let caught =
                if is_held(VK_MENU) { None } else { Key::new(is_held(VK_CONTROL), is_held(VK_SHIFT), key) };
            // SAFETY: `args` lives for this call.
            unsafe { args.SetHandled(true)? };
            post(&proxy, UserEvent::KeyCaught(caught));
        } else if kind == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN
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
    // AltGr reports as Ctrl+Alt; it types characters on Hungarian keyboards.
    if is_held(VK_MENU) {
        return None;
    }
    let (ctrl, shift) = (is_held(VK_CONTROL), is_held(VK_SHIFT));
    let fixed = if ctrl { fixed_shortcut(key, shift) } else { None };
    fixed.or_else(|| keys::find(Key::new(ctrl, shift, key)?))
}

fn is_held(key: VIRTUAL_KEY) -> bool {
    // SAFETY: GetKeyState has no preconditions. A negative value means "held".
    unsafe { GetKeyState(key.0.into()) < 0 }
}

/// With Ctrl, those that cannot be changed.
fn fixed_shortcut(key: u32, shift: bool) -> Option<Shortcut> {
    match u8::try_from(key).ok()? {
        b'0' if !shift => Some(Shortcut::ResetZoom),
        digit @ b'1'..=b'9' if !shift => Some(Shortcut::Tab(digit - b'0')),
        key if u16::from(key) == VK_TAB.0 => Some(Shortcut::Cycle { forward: !shift }),
        _ => None,
    }
}

fn attach_page_events(view: &WebView, id: TabId, proxy: &Sender) -> Result<()> {
    let webview = view.webview();
    let source = proxy.clone();
    // Also fires when a page changes its address without loading, as YouTube does.
    let source_changed = SourceChangedEventHandler::create(Box::new(move |_, args| {
        let mut new_page = BOOL::default();
        if let Some(args) = args {
            // SAFETY: the out-pointer is a valid local; `args` lives for this call.
            unsafe { args.IsNewDocument(&mut new_page)? };
        }
        post(&source, UserEvent::SourceChanged(id, new_page.as_bool()));
        Ok(())
    }));
    let screen = proxy.clone();
    let front = proxy.clone();
    let focused = FocusChangedEventHandler::create(Box::new(move |_, _| {
        post(&front, UserEvent::Focused(id));
        Ok(())
    }));
    // SAFETY: the controller is live and we are on its thread.
    unsafe { view.controller().add_GotFocus(&focused, &mut 0)? };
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

/// Offers to highlight what is selected, at the top of the engine's own menu.
fn attach_marks(view: &WebView, id: TabId, proxy: &Sender) -> Result<()> {
    let proxy = proxy.clone();
    let handler = ContextMenuRequestedEventHandler::create(Box::new(move |view, args| {
        let (Some(view), Some(args)) = (view, args) else { return Ok(()) };
        let mut selected = BOOL::default();
        let (mut page, mut frame) = (PWSTR::null(), PWSTR::null());
        // SAFETY: the out-pointers are valid locals; `take_pwstr` frees each string once; `view` and
        // `args` live for this call.
        unsafe {
            let target = args.ContextMenuTarget()?;
            target.HasSelection(&mut selected)?;
            target.PageUri(&mut page)?;
            target.FrameUri(&mut frame)?;
            // `marks.js` only sees the page itself. `IsRequestedForMainFrame` says no even there.
            if take_pwstr(page) != take_pwstr(frame) || !selected.as_bool() {
                return Ok(());
            }
            let environment = view.cast::<ICoreWebView2_2>()?.Environment()?;
            let environment = environment.cast::<ICoreWebView2Environment9>()?;
            let texts = [tr!("Kiemelés", "Highlight"), tr!("Kiemelés jegyzettel…", "Highlight with a note…")];
            for (at, text) in (0..).zip(texts) {
                let kind = COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_COMMAND;
                let item = environment.CreateContextMenuItem(&HSTRING::from(text), None, kind)?;
                let proxy = proxy.clone();
                let chosen = CustomItemSelectedEventHandler::create(Box::new(move |_, _| {
                    post(&proxy, UserEvent::Mark(id, at == 1));
                    Ok(())
                }));
                item.add_CustomItemSelected(&chosen, &mut 0)?;
                args.MenuItems()?.InsertValueAtIndex(at, &item)?;
            }
        }
        Ok(())
    }));
    // SAFETY: the webview is live and we are on its thread.
    unsafe { view.webview().cast::<ICoreWebView2_11>()?.add_ContextMenuRequested(&handler, &mut 0)? };
    Ok(())
}

/// wry's own hook does not tell whether the user clicked.
// ponytail: a sized window.open is a real popup because sign-in flows need
// window.opener; an unsized one becomes a tab and loses its opener.
fn attach_new_windows(view: &WebView, proxy: &Sender) -> Result<()> {
    let proxy = proxy.clone();
    let handler = NewWindowRequestedEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else { return Ok(()) };
        let (mut clicked, mut sized, mut url) = (BOOL::default(), BOOL::default(), PWSTR::null());
        // SAFETY: the out-pointers are valid locals; `take_pwstr` frees the string once.
        let url = unsafe {
            args.IsUserInitiated(&mut clicked)?;
            args.WindowFeatures()?.HasSize(&mut sized)?;
            args.Uri(&mut url)?;
            take_pwstr(url)
        };
        // The engine refuses these to pages, as they show any content without a site's
        // name, but it would trust us.
        let nameless = ["data:", "filesystem:"].iter().any(|scheme| url.starts_with(scheme));
        if clicked.as_bool() && !sized.as_bool() && !nameless {
            let quick = is_held(VK_SHIFT) && !is_held(VK_CONTROL);
            post(&proxy, if quick { UserEvent::OpenQuick(url) } else { UserEvent::OpenTab(url) });
        }
        // SAFETY: `args` lives for this call.
        unsafe { args.SetHandled(!(clicked.as_bool() && sized.as_bool())) }
    }));
    // SAFETY: the webview is live and we are on its thread.
    unsafe { view.webview().add_NewWindowRequested(&handler, &mut 0)? };
    Ok(())
}

/// Tells when the user zooms, with the page it happened on.
fn attach_zoom(view: &WebView, id: TabId, proxy: &Sender) -> Result<()> {
    let proxy = proxy.clone();
    let handler = ZoomFactorChangedEventHandler::create(Box::new(move |sender, _| {
        let Some(sender) = sender else { return Ok(()) };
        let (mut zoom, mut page) = (0.0, PWSTR::null());
        // SAFETY: the out-pointers are valid locals; `take_pwstr` frees the string once.
        let page = unsafe {
            sender.ZoomFactor(&mut zoom)?;
            sender.CoreWebView2()?.Source(&mut page)?;
            take_pwstr(page)
        };
        post(&proxy, UserEvent::Zoomed(id, page, zoom));
        Ok(())
    }));
    // SAFETY: the controller is live and we are on its thread.
    unsafe { view.controller().add_ZoomFactorChanged(&handler, &mut 0)? };
    Ok(())
}

/// Listens to `names.js` and `offer.js`. This is not the command channel of our own tab strip.
fn attach_page_names(view: &WebView, id: TabId, proxy: &Sender) -> Result<()> {
    let proxy = proxy.clone();
    let handler = WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else { return Ok(()) };
        let (mut names, mut source) = (PWSTR::null(), PWSTR::null());
        // SAFETY: the out-pointer is a valid local; `take_pwstr` frees the string once.
        let (source, names) = unsafe {
            args.Source(&mut source)?;
            args.WebMessageAsJson(&mut names)?;
            (take_pwstr(source), take_pwstr(names))
        };
        post(&proxy, UserEvent::PageNames(id, source, names));
        Ok(())
    }));
    // SAFETY: the webview is live and we are on its thread.
    unsafe { view.webview().add_WebMessageReceived(&handler, &mut 0)? };
    Ok(())
}

/// A frame of a page with a login form in it, and its address when it said so.
struct LoginFrame {
    frame: ICoreWebView2Frame2,
    page: String,
}

impl LoginFrame {
    fn run(&self, script: &str) -> Result<()> {
        let done = ExecuteScriptCompletedHandler::create(Box::new(|_, _| Ok(())));
        // SAFETY: we are on the thread of the frame, and the string outlives the call.
        unsafe { self.frame.ExecuteScript(&HSTRING::from(script), &done)? };
        Ok(())
    }
}

/// Known to our own script only; see `offer.js`.
fn frame_key() -> &'static str {
    static KEY: OnceLock<String> = OnceLock::new();
    KEY.get_or_init(|| {
        format!("{:016x}{:016x}", RandomState::new().hash_one(1), RandomState::new().hash_one(2))
    })
}

/// Listens to `offer.js` in the frames of a page.
fn attach_login_frames(
    view: &WebView,
    id: TabId,
    proxy: &Sender,
    last: &Rc<RefCell<Option<LoginFrame>>>,
) -> Result<()> {
    let (proxy, last) = (proxy.clone(), last.clone());
    let created = FrameCreatedEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else { return Ok(()) };
        // SAFETY: `args` lives for this call.
        let frame = unsafe { args.Frame()? }.cast::<ICoreWebView2Frame2>()?;
        let (proxy, last) = (proxy.clone(), last.clone());
        let said = FrameWebMessageReceivedEventHandler::create(Box::new(move |frame, args| {
            let (Some(frame), Some(args)) = (frame, args) else { return Ok(()) };
            let (mut text, mut page) = (PWSTR::null(), PWSTR::null());
            // SAFETY: the out-pointers are valid locals; `take_pwstr` frees each string once.
            let (page, text) = unsafe {
                args.Source(&mut page)?;
                args.WebMessageAsJson(&mut text)?;
                (take_pwstr(page), take_pwstr(text))
            };
            #[derive(Deserialize)]
            struct Signed {
                key: String,
            }
            if serde_json::from_str::<Signed>(&text).is_ok_and(|said| said.key == frame_key()) {
                *last.borrow_mut() = Some(LoginFrame { frame: frame.cast()?, page: page.clone() });
                post(&proxy, UserEvent::FrameLogin(id, page, text));
            }
            Ok(())
        }));
        // SAFETY: the frame is live and we are on its thread.
        unsafe { frame.add_WebMessageReceived(&said, &mut 0) }
    }));
    // SAFETY: the webview is live and we are on its thread.
    unsafe { view.webview().cast::<ICoreWebView2_4>()?.add_FrameCreated(&created, &mut 0)? };
    Ok(())
}

fn attach_icon_and_sound(view: &WebView, id: TabId, proxy: &Sender) -> Result<()> {
    let icons = proxy.clone();
    let icon_changed = FaviconChangedEventHandler::create(Box::new(move |sender, _| {
        let Some(sender) = sender else { return Ok(()) };
        let sender = sender.cast::<ICoreWebView2_15>()?;
        let (mut address, mut page) = (PWSTR::null(), PWSTR::null());
        // SAFETY: the out-pointers are valid locals; `take_pwstr` frees each string once.
        let (address, page) = unsafe {
            sender.FaviconUri(&mut address)?;
            let address = take_pwstr(address);
            sender.Source(&mut page)?;
            (address, take_pwstr(page))
        };
        if address.is_empty() {
            // The engine's own globe: between two pages, and where a site has no icon.
            post(&icons, UserEvent::Icon(id, page, None));
            return Ok(());
        }
        let icons = icons.clone();
        let read = GetFaviconCompletedHandler::create(Box::new(move |_, png| {
            let page = page.clone();
            post(&icons, UserEvent::Icon(id, page, png.and_then(|png| data_address(&png, "png", MAX_ICON))));
            Ok(())
        }));
        // SAFETY: `sender` lives for this call.
        unsafe { sender.GetFavicon(COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG, &read) }
    }));
    let sound = proxy.clone();
    let sound_changed = IsDocumentPlayingAudioChangedEventHandler::create(Box::new(move |sender, _| {
        let Some(sender) = sender else { return Ok(()) };
        let mut playing = BOOL::default();
        // SAFETY: the out-pointer is a valid local; `sender` lives for this call.
        unsafe { sender.cast::<ICoreWebView2_8>()?.IsDocumentPlayingAudio(&mut playing)? };
        post(&sound, UserEvent::Playing(id, playing.as_bool()));
        Ok(())
    }));
    // SAFETY: the webview is live and we are on its thread.
    unsafe {
        view.webview().cast::<ICoreWebView2_15>()?.add_FaviconChanged(&icon_changed, &mut 0)?;
        view.webview()
            .cast::<ICoreWebView2_8>()?
            .add_IsDocumentPlayingAudioChanged(&sound_changed, &mut 0)?;
    }
    Ok(())
}

/// `None` for an empty picture, or an unreasonably large one.
fn data_address(picture: &IStream, format: &str, limit: usize) -> Option<String> {
    let mut bytes = Vec::new();
    let mut part = [0u8; 4096];
    loop {
        let mut read = 0;
        // SAFETY: the pointer and the size describe `part`, and `read` is a valid local.
        unsafe { picture.Read(part.as_mut_ptr().cast(), part.len() as u32, Some(&mut read)) }.ok().ok()?;
        if read == 0 {
            break;
        }
        bytes.extend_from_slice(&part[..read as usize]);
        if bytes.len() > limit {
            return None;
        }
    }
    (!bytes.is_empty()).then(|| format!("data:image/{format};base64,{}", BASE64_STANDARD.encode(bytes)))
}

fn zoom_of(view: &WebView) -> Result<f64> {
    let mut zoom = 1.0;
    // SAFETY: the out-pointer is a valid local, and the controller is live on its thread.
    unsafe { view.controller().ZoomFactor(&mut zoom)? };
    Ok(zoom)
}

/// For a page that nobody sees: no sound, no dialogs and no questions.
fn keep_quiet(view: &WebView) -> Result<()> {
    set_muted(view, true)?;
    let deny = PermissionRequestedEventHandler::create(Box::new(|_, args| {
        let Some(args) = args else { return Ok(()) };
        // SAFETY: the engine passes live arguments. A refusal for now must not be kept for the site.
        unsafe {
            args.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY)?;
            args.cast::<ICoreWebView2PermissionRequestedEventArgs3>()?.SetSavesInProfile(false)
        }
    }));
    let webview = view.webview();
    // SAFETY: the webview is live and we are on its thread.
    unsafe {
        webview.Settings()?.SetAreDefaultScriptDialogsEnabled(false)?;
        webview.add_PermissionRequested(&deny, &mut 0)?;
    }
    Ok(())
}

fn set_muted(view: &WebView, muted: bool) -> Result<()> {
    // SAFETY: the webview is live and we are on its thread.
    unsafe { view.webview().cast::<ICoreWebView2_8>()?.SetIsMuted(muted)? };
    Ok(())
}

fn add_css(view: &WebView, css: &str) -> Result<()> {
    if css.is_empty() {
        return Ok(());
    }
    // An adopted sheet works even where the page's own policy forbids inline styles.
    let script = format!(
        "{{ const sheet = new CSSStyleSheet(); sheet.replaceSync({}); document.adoptedStyleSheets.push(sheet) }}",
        serde_json::to_string(css)?
    );
    Ok(view.evaluate_script(&script)?)
}

/// Unlike [`add_css`] this replaces what it set before, so that hiding can be taken back.
fn set_hidden(view: &WebView, css: &str) -> Result<()> {
    let script = format!(
        "{{ const sheet = window.__morayHidden ?? new CSSStyleSheet(); sheet.replaceSync({}); \
         Object.defineProperty(window, '__morayHidden', {{ value: sheet, configurable: true }}); \
         if (!document.adoptedStyleSheets.includes(sheet)) document.adoptedStyleSheets.push(sheet) }}",
        serde_json::to_string(css)?
    );
    Ok(view.evaluate_script(&script)?)
}

/// Answers every request of the page; `main_url` is where the tab itself is going.
fn attach_blocker(
    view: &WebView,
    id: TabId,
    blocker: Rc<Blocker>,
    report: Rc<RefCell<Report>>,
    main_url: Rc<RefCell<String>>,
    no_sale: bool,
) -> Result<()> {
    let (webview, environment) = (view.webview(), view.environment());
    let handler = WebResourceRequestedEventHandler::create(Box::new(move |sender, args| {
        let (Some(sender), Some(args)) = (sender, args) else { return Ok(()) };
        let (mut page, mut url) = (PWSTR::null(), PWSTR::null());
        let mut context = COREWEBVIEW2_WEB_RESOURCE_CONTEXT::default();
        // SAFETY: the out-pointers are valid locals; `take_pwstr` frees each string once.
        let (page, url) = unsafe {
            args.ResourceContext(&mut context)?;
            sender.Source(&mut page)?;
            let request = args.Request()?;
            request.Uri(&mut url)?;
            if no_sale {
                request.Headers()?.SetHeader(w!("Sec-GPC"), w!("1"))?;
            }
            (take_pwstr(page), take_pwstr(url))
        };
        let kind = match context {
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT => {
                if main_url.borrow().split('#').next() == url.split('#').next() {
                    // The user is going there: never block it.
                    report.borrow_mut().new_page(id);
                    if blocker.is_on(&url)
                        && let Some(clean) = address::without_tracking(&url)
                    {
                        let mut method = PWSTR::null();
                        // SAFETY: as above; the header is a valid string for the call.
                        unsafe {
                            args.Request()?.Method(&mut method)?;
                            if take_pwstr(method) == "GET" {
                                let header = HSTRING::from(format!("Location: {clean}"));
                                let response =
                                    environment.CreateWebResourceResponse(None, 302, w!("Found"), &header)?;
                                args.SetResponse(&response)?;
                            }
                        }
                    }
                    return Ok(());
                }
                "subdocument"
            }
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT => "script",
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE => "image",
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET => "stylesheet",
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FONT => "font",
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA => "media",
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING => "ping",
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_WEBSOCKET => "websocket",
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH | COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST => {
                "xmlhttprequest"
            }
            _ => "other",
        };
        if blocker.blocks(&url, &page, kind) {
            report.borrow_mut().add(id, &url);
            // SAFETY: the environment is alive and the strings are static.
            unsafe {
                let response = environment.CreateWebResourceResponse(None, 403, w!("Blocked"), w!(""))?;
                args.SetResponse(&response)?;
            }
        }
        Ok(())
    }));
    // SAFETY: the webview is live and we are on its thread.
    unsafe {
        webview.cast::<ICoreWebView2_22>()?.AddWebResourceRequestedFilterWithRequestSourceKinds(
            w!("*"),
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
            COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL,
        )?;
        webview.add_WebResourceRequested(&handler, &mut 0)?;
    }
    Ok(())
}

fn private_title() -> String {
    tr!("Moray – privát", "Moray – private")
}

fn data_dir() -> Result<PathBuf> {
    if let Some(dir) = std::env::var_os("MORAY_DATA") {
        return Ok(dir.into());
    }
    let base = std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA is not set")?;
    data_in(Path::new(&base))
}

/// Until December 2026 the browser was called Hellbender. Its data moves as a whole or not at all.
fn data_in(base: &Path) -> Result<PathBuf> {
    let (data, old) = (base.join("Moray"), base.join("Hellbender"));
    if !data.exists() && old.join("pages.db").exists() {
        std::fs::rename(&old, &data).map_err(|error| {
            tr!(
                "Az adataid átviteléhez zárd be a Hellbender minden ablakát, aztán indítsd újra a Moray böngészőt. ({error})",
                "To move your data, close every window of Hellbender, then start Moray again. ({error})"
            )
        })?;
    }
    Ok(data)
}

/// Installs or removes the program, after asking.
fn set_up(remove: bool, update: bool) -> Result<()> {
    let question = if remove {
        tr!(
            "Eltávolítod a Moray böngészőt?\n\nA könyvjelzőid, a jelszavaid és a többi adatod a gépeden marad.",
            "Remove Moray?\n\nYour bookmarks, passwords and other data stay on this computer."
        )
    } else {
        tr!(
            "Telepíted a Moray {} változatát?\n\n\
             Csak a te felhasználódnak települ, a Start menübe kerül, és a Windows beállításaiban távolítható el.",
            "Install Moray {}?\n\n\
             It is installed for you only, appears in the Start menu, and can be removed in the settings of Windows.",
            env!("CARGO_PKG_VERSION")
        )
    };
    if !update && message(None, &question, MB_YESNO | MB_ICONQUESTION) != IDYES {
        return Ok(());
    }
    let data = data_dir()?;
    let closed_by = Instant::now() + Duration::from_secs(20);
    while update && install::is_running(&data) && Instant::now() < closed_by {
        std::thread::sleep(Duration::from_millis(100));
    }
    while install::is_running(&data) {
        let text = tr!(
            "A Moray most fut. Zárd be az ablakait, aztán kattints az Ismét gombra.",
            "Moray is running. Close its windows, then click Retry."
        );
        if message(None, &text, MB_RETRYCANCEL | MB_ICONWARNING) != IDRETRY {
            return Ok(());
        }
    }
    if remove {
        Apps::load(&data).remove_all()?;
        install::uninstall()?;
        let text = tr!(
            "A Moray böngészőt eltávolítottam. Az adataid itt maradtak:\n{}",
            "Moray has been removed. Your data is still here:\n{}",
            data.display()
        );
        message(None, &text, MB_ICONINFORMATION);
    } else {
        std::process::Command::new(install::install(update)?).spawn()?;
    }
    Ok(())
}

fn run() -> Result<()> {
    let (switches, urls): (Vec<_>, Vec<_>) = std::env::args().skip(1).partition(|arg| arg.starts_with("--"));
    let has = |name| switches.iter().any(|switch| switch == name);
    if has(REGISTER) {
        return Ok(default_browser::register(&std::env::current_exe()?)?);
    }
    if has(UNREGISTER) {
        return Ok(default_browser::unregister()?);
    }
    let remove = has(UNINSTALL);
    if remove || install::is_setup(&std::env::current_exe()?) {
        return set_up(remove, has(UPDATE));
    }
    language::set(Settings::load(&data_dir()?.join("settings.json")).language);
    keys::load(&data_dir()?.join("keys.json"));
    let app = switches.iter().find_map(|switch| switch.strip_prefix(apps::SWITCH));
    let app = app.filter(|url| store::is_web(url));
    if let (Some(link), false) = (urls.first(), has(PRIVATE) || app.is_some()) {
        // This process was just started by the user, so it may pass on the right to come forward.
        // SAFETY: no preconditions. If it fails, the taskbar button flashes instead.
        let _ = unsafe { AllowSetForegroundWindow(ASFW_ANY) };
        if instance::send(&data_dir()?, link) {
            return Ok(());
        }
    }
    STARTED.get_or_init(Instant::now);
    let event_loop = EventLoopBuilder::<Posted>::with_user_event().build();
    let (mut browser, saved) = Browser::new(&event_loop, event_loop.create_proxy(), has(PRIVATE), app)?;
    browser.layout()?;
    let start = app.map(str::to_owned);
    let start = start.or_else(|| address::resolve(urls.first()?, browser.common.settings.search));
    let mut saved = saved.into_iter();
    browser.restore_tabs(saved.next().unwrap_or_default().tabs);
    let mut others = Vec::new();
    for window in saved {
        match browser.sibling(&event_loop, window.place) {
            Ok(mut other) => {
                other.restore_tabs(window.tabs);
                others.push(other);
            }
            Err(error) => {
                eprintln!("a window of the last run: {error}");
                browser.restore_tabs(window.tabs);
            }
        }
    }
    // Nothing is saved before all of them are back.
    for other in &mut others {
        other.layout()?;
        other.sync()?;
    }
    if browser.common.session_lock.is_some() {
        let proxy = browser.proxy.to(ANY_WINDOW);
        log(instance::receive(&data_dir()?, move |link| post(&proxy, UserEvent::OpenLink(link))));
    }
    match start {
        Some(url) => browser.open_tab(&url)?,
        None if browser.tabs.active().is_some() => {
            browser.sync()?;
            browser.focus_page()?;
        }
        None => browser.open_tab(BLANK)?,
    }

    let check_after = |windows: &Windows| {
        let sleep = windows.settings().limits(false).sleep;
        Instant::now() + (sleep / 4).clamp(Duration::from_millis(500), Duration::from_secs(60))
    };
    let mut windows = Windows::new(others, browser);
    let mut next_check = check_after(&windows);
    event_loop.run(move |event, target, flow| {
        if windows.is_empty() {
            return;
        }
        let result = match event {
            Event::NewEvents(StartCause::ResumeTimeReached { .. }) => {
                next_check = check_after(&windows);
                windows.rest_tabs()
            }
            Event::UserEvent((window, event)) => {
                windows.handle(target, window.load(Ordering::Relaxed), event)
            }
            Event::WindowEvent { window_id, event, .. } => windows.window_event(window_id, &event),
            _ => Ok(()),
        };
        // One failed page call must not take the other tabs down.
        if let Err(error) = result {
            eprintln!("error: {error}");
        }
        // The process exits without dropping, but closing a window has dropped its pages.
        *flow = if windows.is_empty() { ControlFlow::Exit } else { ControlFlow::WaitUntil(next_check) };
    })
}

fn main() {
    language::set(Language::Auto); // until the settings are read
    if let Err(error) = run() {
        let text = HSTRING::from(tr!(
            "Hiba történt a Moray böngészőben:\n{error}",
            "Something went wrong in Moray:\n{error}"
        ));
        // SAFETY: both strings are valid and null-terminated for the call.
        unsafe { MessageBoxW(None, &text, w!("Moray"), MB_ICONERROR) };
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_of_the_old_name_moves_whole_or_not_at_all() {
        let base = std::env::temp_dir().join(format!("moray-move-{}", std::process::id()));
        let old = base.join("Hellbender");
        std::fs::create_dir_all(old.join("EBWebView")).unwrap();
        std::fs::write(old.join("pages.db"), "pages").unwrap();

        let open = std::fs::File::open(old.join("pages.db")).unwrap();
        assert!(data_in(&base).is_err(), "still in use");
        assert!(old.join("pages.db").exists() && !base.join("Moray").exists());
        drop(open);

        let data = data_in(&base).unwrap();
        assert_eq!(std::fs::read_to_string(data.join("pages.db")).unwrap(), "pages");
        assert!(data.join("EBWebView").exists() && !old.exists());

        // Started once more by its old name: what it leaves there must not replace anything.
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("pages.db"), "other").unwrap();
        assert_eq!(std::fs::read_to_string(data_in(&base).unwrap().join("pages.db")).unwrap(), "pages");
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn titles_become_names_of_files() {
        assert_eq!(file_name("a/b: \"c\"?\n<d>..."), "a b c d");
        assert_eq!(file_name(" ... "), "Moray");
        assert_eq!(file_name(&"ő".repeat(200)).chars().count(), 80);
    }

    #[test]
    fn some_keys_stay_as_they_are() {
        let key = |key: u8, shift| fixed_shortcut(key.into(), shift);
        assert_eq!(fixed_shortcut(VK_TAB.0.into(), true), Some(Shortcut::Cycle { forward: false }));
        assert_eq!((key(b'9', false), key(b'9', true)), (Some(Shortcut::Tab(9)), None));
        assert_eq!((key(b'0', false), key(b'T', false)), (Some(Shortcut::ResetZoom), None));
    }
}
