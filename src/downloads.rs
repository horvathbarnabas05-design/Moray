//! Files that pages send. The engine fetches them and checks them for danger; here is the list
//! that the bar shows, and what the user can do with it.

use std::{
    path::{Path, PathBuf},
    process::Command,
};

use serde::{Deserialize, Serialize};
use webview2_com::{
    DownloadStartingEventHandler,
    Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON,
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_BLOCKED_BY_POLICY,
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_MALICIOUS,
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_NO_SPACE,
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_SECURITY_CHECK_FAILED,
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED,
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_PAUSED, COREWEBVIEW2_DOWNLOAD_STATE,
        COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED, COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS, ICoreWebView2_4,
        ICoreWebView2_13, ICoreWebView2Deferral, ICoreWebView2DownloadOperation,
        ICoreWebView2DownloadStartingEventArgs, ICoreWebView2Profile,
    },
    StateChangedEventHandler, take_pwstr,
};
use windows::{
    Win32::{
        Foundation::HWND,
        System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
        UI::{
            Shell::{FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog, SIGDN_FILESYSPATH, ShellExecuteW},
            WindowsAndMessaging::{HWND_MESSAGE, SW_SHOWNORMAL},
        },
    },
    core::{BOOL, HSTRING, Interface, PWSTR, w},
};
use wry::{WebView, WebViewExtWindows};

use crate::{
    ANY_WINDOW, BLANK, Result, Sender, Shared, UserEvent, block::host, language::tr, post, tabs::TabId,
};

struct Download {
    id: u32,
    tab: TabId,
    operation: ICoreWebView2DownloadOperation,
    /// The engine waits with it until the user has chosen a place.
    waiting: Option<(ICoreWebView2DownloadStartingEventArgs, ICoreWebView2Deferral)>,
}

/// The latest first. Forgotten on exit; the files stay.
#[derive(Default)]
pub struct Downloads {
    list: Vec<Download>,
    last: u32,
    /// Views of closed tabs whose downloads go on. Without its view a download could no longer be
    /// watched, and the engine never came back from a call to stop it.
    views: Vec<(TabId, WebView)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum State {
    Running,
    Paused,
    Done,
    Failed,
}

#[derive(Serialize)]
pub struct UiDownload {
    id: u32,
    name: String,
    site: String,
    state: State,
    /// Why it failed.
    reason: String,
    received: i64,
    /// Not positive if the site does not say.
    total: i64,
    can_resume: bool,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Open,
    Show,
    Pause,
    Resume,
    Cancel,
    Remove,
}

impl Download {
    fn state(&self) -> Result<(State, COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON)> {
        let mut state = COREWEBVIEW2_DOWNLOAD_STATE::default();
        let mut reason = COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON::default();
        // SAFETY: the out-pointers are valid locals; `operation` holds a reference.
        unsafe {
            self.operation.State(&mut state)?;
            self.operation.InterruptReason(&mut reason)?;
        }
        let state = match state {
            COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS => State::Running,
            COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED => State::Done,
            _ if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_PAUSED => State::Paused,
            _ => State::Failed,
        };
        Ok((state, reason))
    }

    fn is_running(&self) -> bool {
        self.state().is_ok_and(|(state, _)| state == State::Running)
    }

    fn is_paused(&self) -> bool {
        self.state().is_ok_and(|(state, _)| state == State::Paused)
    }

    /// It runs, waits, or could go on after a mishap.
    fn is_open(&self) -> bool {
        let mut can_resume = BOOL::default();
        // SAFETY: the out-pointer is a valid local; `operation` holds a reference.
        let asked = unsafe { self.operation.CanResume(&mut can_resume) };
        self.is_running() || asked.is_ok() && can_resume.as_bool()
    }

    fn path(&self) -> Result<PathBuf> {
        let mut path = PWSTR::null();
        // SAFETY: the out-pointer is a valid local; `take_pwstr` frees the string once.
        Ok(unsafe {
            self.operation.ResultFilePath(&mut path)?;
            take_pwstr(path)
        }
        .into())
    }

    fn show(&self) -> Result<UiDownload> {
        let (state, reason) = self.state()?;
        let (mut received, mut total, mut can_resume, mut url) = (0, 0, BOOL::default(), PWSTR::null());
        // SAFETY: the out-pointers are valid locals; `take_pwstr` frees the string once.
        let url = unsafe {
            self.operation.BytesReceived(&mut received)?;
            self.operation.TotalBytesToReceive(&mut total)?;
            self.operation.CanResume(&mut can_resume)?;
            self.operation.Uri(&mut url)?;
            take_pwstr(url)
        };
        Ok(UiDownload {
            id: self.id,
            name: self.path()?.file_name().unwrap_or_default().to_string_lossy().into(),
            site: host(&url).unwrap_or_default(),
            state,
            reason: match reason {
                COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED => tr!("leállítva", "stopped"),
                COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_NO_SPACE => {
                    tr!("nincs elég hely a lemezen", "not enough room on the disk")
                }
                COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_MALICIOUS
                | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_BLOCKED_BY_POLICY
                | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_SECURITY_CHECK_FAILED => {
                    tr!("letiltva, mert veszélyes lehet", "blocked, it may be dangerous")
                }
                _ => tr!("megszakadt", "interrupted"),
            },
            received,
            total,
            can_resume: can_resume.as_bool(),
        })
    }
}

impl Downloads {
    pub fn show(&self) -> Vec<UiDownload> {
        self.list
            .iter()
            .filter(|download| download.waiting.is_none())
            .filter_map(|one| one.show().ok())
            .collect()
    }

    pub fn len(&self) -> usize {
        self.list.len()
    }

    pub fn is_running(&self) -> bool {
        self.list.iter().any(Download::is_running)
    }

    /// Whether the view of `tab` has to stay for a download.
    pub fn need(&self, tab: TabId) -> bool {
        self.list.iter().any(|download| download.tab == tab && download.is_open())
    }

    /// Takes over the view of a closed tab for as long as its downloads need it. Its page goes.
    pub fn keep(&mut self, tab: TabId, view: WebView) -> Result<()> {
        if self.need(tab) {
            view.load_url(BLANK)?;
            view.set_visible(false)?;
            view.reparent(HWND_MESSAGE.0 as isize)?; // its window may close
            self.views.push((tab, view));
        }
        Ok(())
    }

    /// Returns the views that nothing needs any more. Closing one may let other events in, so the
    /// caller drops them when nothing is borrowed.
    pub fn spare_views(&mut self) -> Vec<(TabId, WebView)> {
        let (kept, spare) = std::mem::take(&mut self.views).into_iter().partition(|(tab, _)| self.need(*tab));
        self.views = kept;
        spare
    }

    /// The place that the engine proposes for a download that waits for the user.
    pub fn proposed(&self, id: u32) -> Option<PathBuf> {
        let (args, _) = self.find(id)?.waiting.as_ref()?;
        let mut path = PWSTR::null();
        // SAFETY: the out-pointer is a valid local; `take_pwstr` frees the string once.
        unsafe { args.ResultFilePath(&mut path) }.ok()?;
        Some(take_pwstr(path).into())
    }

    /// Lets it start at `path`, or drops it.
    pub fn answer(&mut self, id: u32, path: Option<&Path>) -> Result<()> {
        let Some(index) = self.list.iter().position(|download| download.id == id) else { return Ok(()) };
        let Some((args, deferral)) = self.list[index].waiting.take() else { return Ok(()) };
        // SAFETY: both objects are alive, and we are on their thread.
        unsafe {
            match path {
                Some(path) => args.SetResultFilePath(&HSTRING::from(path))?,
                None => {
                    self.list.remove(index);
                    args.SetCancel(true)?;
                }
            }
            Ok(deferral.Complete()?)
        }
    }

    pub fn act(&mut self, id: u32, action: Action) -> Result<()> {
        let Some(download) = self.find(id) else { return Ok(()) };
        // SAFETY: the operation is alive and we are on its thread.
        unsafe {
            match action {
                Action::Pause => download.operation.Pause()?,
                Action::Resume => download.operation.Resume()?,
                Action::Cancel => download.operation.Cancel()?,
                Action::Remove => self.list.retain(|download| download.id != id || download.is_running()),
                Action::Open | Action::Show => {}
            }
        }
        Ok(())
    }

    /// Where a finished file is.
    pub fn finished(&self, id: u32) -> Option<PathBuf> {
        self.find(id).filter(|download| matches!(download.state(), Ok((State::Done, _))))?.path().ok()
    }

    /// Leaves only what still runs or can go on.
    pub fn clear(&mut self) {
        self.list
            .retain(|download| download.waiting.is_some() || download.is_running() || download.is_paused());
    }

    fn find(&self, id: u32) -> Option<&Download> {
        self.list.iter().find(|download| download.id == id)
    }
}

/// Windows asks before it runs a program from the internet: the engine marks the file.
pub fn open(path: &Path, window: HWND) -> Result<()> {
    // SAFETY: the strings outlive the call and the window is ours.
    let done =
        unsafe { ShellExecuteW(Some(window), w!("open"), &HSTRING::from(path), None, None, SW_SHOWNORMAL) };
    // By the rules of this old call, more than 32 means success.
    if done.0 as usize > 32 {
        Ok(())
    } else {
        Err(tr!("Nem tudtam megnyitni:\n{}", "Could not open:\n{}", path.display()).into())
    }
}

pub fn show_in_folder(path: &Path) -> Result<()> {
    use std::os::windows::process::CommandExt;
    // Explorer has its own rules for quotes. The name of a file cannot hold one.
    Command::new("explorer").raw_arg(format!("/select,\"{}\"", path.display())).spawn()?;
    Ok(())
}

pub fn attach(
    view: &WebView,
    tab: TabId,
    downloads: Shared<Downloads>,
    sender: Sender,
    ask: impl Fn() -> bool + 'static,
) -> Result<()> {
    let anywhere = sender.to(ANY_WINDOW); // the window of the page may close before the end
    let handler = DownloadStartingEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else { return Ok(()) };
        // SAFETY: `args` is alive, and so is the operation it hands out; we are on their thread.
        unsafe {
            args.SetHandled(true)?; // the engine would open a list of its own
            let operation = args.DownloadOperation()?;
            let changed = anywhere.clone();
            let changes = StateChangedEventHandler::create(Box::new(move |_, _| {
                post(&changed, UserEvent::DownloadChanged);
                Ok(())
            }));
            operation.add_StateChanged(&changes, &mut 0)?;
            let waiting = if ask() { Some((args.clone(), args.GetDeferral()?)) } else { None };
            let mut all = downloads.borrow_mut();
            all.last += 1;
            let id = all.last;
            post(
                &anywhere,
                if waiting.is_some() { UserEvent::AskWhere(id) } else { UserEvent::DownloadChanged },
            );
            post(&sender, UserEvent::DownloadStarted(tab));
            all.list.insert(0, Download { id, tab, operation, waiting });
        }
        Ok(())
    }));
    // SAFETY: the webview is live and we are on its thread.
    unsafe { view.webview().cast::<ICoreWebView2_4>()?.add_DownloadStarting(&handler, &mut 0)? };
    Ok(())
}

fn profile(view: &WebView) -> Result<ICoreWebView2Profile> {
    // SAFETY: the webview is live and we are on its thread.
    Ok(unsafe { view.webview().cast::<ICoreWebView2_13>()?.Profile()? })
}

/// Where files go. The engine remembers it.
pub fn folder(view: &WebView) -> Result<String> {
    let mut path = PWSTR::null();
    // SAFETY: the out-pointer is a valid local; `take_pwstr` frees the string once.
    unsafe { profile(view)?.DefaultDownloadFolderPath(&mut path)? };
    Ok(take_pwstr(path))
}

/// Asks for another folder; the user may change their mind.
pub fn choose_folder(view: &WebView, window: HWND) -> Result<()> {
    // SAFETY: COM runs on this thread, `window` is ours, and `take_pwstr` frees the string once.
    unsafe {
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        dialog.SetOptions(dialog.GetOptions()? | FOS_PICKFOLDERS)?;
        if dialog.Show(Some(window)).is_err() {
            return Ok(()); // cancelled
        }
        let path = take_pwstr(dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?);
        Ok(profile(view)?.SetDefaultDownloadFolderPath(&HSTRING::from(path))?)
    }
}
