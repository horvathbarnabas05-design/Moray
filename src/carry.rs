//! The windows of the program, and what goes on between them: a tab that is dragged out of its strip
//! gets a window of its own, and joins another one when it is dropped on that strip.

use std::{path::Path, process::Command};

use tao::{
    dpi::PhysicalPosition, event::WindowEvent, event_loop::EventLoopWindowTarget,
    platform::windows::WindowExtWindows, window::WindowId,
};
use windows::Win32::{
    Foundation::{HWND, POINT},
    UI::WindowsAndMessaging::{GetCursorPos, HWND_TOP, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetWindowPos},
};

use crate::{
    ANY_WINDOW, Browser, Posted, Result, TabAction, UPDATE, UiCommand, UserEvent, language::tr,
    settings::Settings, sites::same_zoom, store::Place, tabs::TabId,
};

/// Where the mouse holds a window that is carried by its only tab, from the left.
const GRAB: f64 = 120.0;

/// A window that follows the mouse with its only tab.
struct Carried {
    window: u32,
    /// The window on whose strip the mouse is.
    over: Option<u32>,
}

/// What the other windows have to do after one has handled an event.
type Spread = Box<dyn Fn(&mut Browser) -> Result<()>>;

pub struct Windows {
    /// The one used last comes last.
    list: Vec<Browser>,
    carried: Option<Carried>,
}

impl Windows {
    /// `front` is the one to be used first.
    pub fn new(mut others: Vec<Browser>, front: Browser) -> Self {
        if !others.is_empty() {
            front.window.set_focus(); // the others opened above it
        }
        front.common.session.borrow_mut().front = front.number();
        others.push(front);
        Self { list: others, carried: None }
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    pub fn settings(&self) -> Settings {
        self.list[0].common.settings
    }

    pub fn rest_tabs(&mut self) -> Result<()> {
        self.list.iter_mut().try_for_each(Browser::rest_tabs)?;
        // A window may have been moved, which saves nothing by itself.
        self.list.iter().try_for_each(Browser::save_session)
    }

    pub fn window_event(&mut self, id: WindowId, event: &WindowEvent) -> Result<()> {
        let Some(at) = self.list.iter().position(|browser| browser.window.id() == id) else { return Ok(()) };
        match event {
            WindowEvent::CloseRequested => self.close(at),
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => self.list[at].resized(),
            WindowEvent::Moved(_) => self.list[at].notify_moved(),
            WindowEvent::Focused(true) => {
                let browser = self.list.remove(at);
                browser.common.session.borrow_mut().front = browser.number();
                self.list.push(browser);
                Ok(())
            }
            _ => Ok(()),
        }
    }

    pub fn handle(
        &mut self,
        target: &EventLoopWindowTarget<Posted>,
        window: u32,
        event: UserEvent,
    ) -> Result<()> {
        let at = if window == ANY_WINDOW { Some(self.list.len() - 1) } else { self.find(window) };
        let Some(at) = at else { return Ok(()) }; // closed in the meantime
        let spread: Option<Spread> = match &event {
            &UserEvent::Ui(UiCommand::CarryTab { id, x, y }) => return self.carry(target, at, id, (x, y)),
            UserEvent::Ui(UiCommand::PutTabDown) => return self.put_down(),
            UserEvent::Ui(UiCommand::Quit) => return self.quit(at),
            UserEvent::Updated(Some(setup)) => return self.update(at, setup),
            &UserEvent::Ui(UiCommand::TabMenu { id }) => {
                return self.list[at].tab_menu(id, self.list.len() > 1);
            }
            &UserEvent::Tab(id, TabAction::NewWindow) => {
                let corner = self.list[at].window.outer_position()?;
                let number =
                    self.tear(target, at, id, PhysicalPosition::new(corner.x + 40, corner.y + 40))?;
                return self.come_forward(number);
            }
            &UserEvent::Tab(id, TabAction::OtherWindow) => {
                let Some(other) = self.list.iter().rfind(|browser| browser.number() != window) else {
                    return Ok(());
                };
                let other = other.number();
                self.join(window, id, other)?;
                return self.come_forward(other);
            }
            UserEvent::DownloadChanged
            | UserEvent::Ui(UiCommand::Download { .. } | UiCommand::ClearDownloads) => {
                self.list[at].handle(event)?;
                return self.list.iter().try_for_each(Browser::show_downloads);
            }
            UserEvent::Ui(UiCommand::Background { .. }) => Some(Box::new(|other| other.send_background())),
            UserEvent::Forget(page) => {
                let page = page.clone();
                Some(Box::new(move |other| other.leave_site(&page)))
            }
            UserEvent::Forgotten(_) => Some(Box::new(|other| {
                other.return_to_site();
                other.sync()
            })),
            UserEvent::Ui(UiCommand::RestoreBackup { .. }) => Some(Box::new(Browser::show_restored)),
            UserEvent::Ui(UiCommand::ToggleBlocking) => Some(Box::new(|other| other.set_youtube_scripts())),
            UserEvent::Ui(UiCommand::ToggleLight) => Some(Box::new(|other| other.darken_all())),
            UserEvent::KeyCaught(_) | UserEvent::Ui(UiCommand::DropKey { .. } | UiCommand::ResetKeys) => {
                Some(Box::new(|other| other.send_keys("")))
            }
            UserEvent::Ui(UiCommand::Unmark { id }) => {
                let page = self.list[at].common.store.page_of_mark(*id)?.unwrap_or_default();
                Some(Box::new(move |other| other.redraw_marks(&page)))
            }
            UserEvent::Ui(UiCommand::RestoreHidden { .. }) => {
                let page = self.list[at].active_view().map(|view| view.url()).transpose()?;
                Some(Box::new(move |other| other.apply_hidden(page.as_deref().unwrap_or_default())))
            }
            UserEvent::PageNames(id, page, _) if self.list[at].picking == Some(*id) => {
                let page = page.clone();
                Some(Box::new(move |other| other.apply_hidden(&page)))
            }
            // The engine reports many that change nothing.
            UserEvent::Zoomed(_, page, zoom)
                if !same_zoom(self.list[at].common.sites.borrow().zoom(page), *zoom) =>
            {
                Some(Box::new(|other| other.apply_zooms(None)))
            }
            _ => None,
        };
        let before = self.settings_of(at);
        let stays = self.list[at].handle(event)?;
        let settings = self.settings_of(at);
        for (_, other) in self.list.iter_mut().enumerate().filter(|(index, _)| *index != at) {
            if settings != before {
                other.common.settings = settings;
                other.apply_language()?;
                other.apply_theme()?;
                if settings.dark_pages != before.dark_pages {
                    other.darken_all()?;
                }
                other.layout()?;
                other.sync()?;
            }
            if let Some(spread) = &spread {
                spread(other)?;
            }
        }
        if stays { Ok(()) } else { self.close(at) }
    }

    fn settings_of(&self, at: usize) -> Settings {
        self.list[at].common.settings
    }

    fn find(&self, window: u32) -> Option<usize> {
        self.list.iter().position(|browser| browser.number() == window)
    }

    /// Asks first if that would cut off a download.
    fn may_quit(&self, at: usize) -> bool {
        let running = self.list[at].common.downloads.borrow().is_running();
        !running
            || self.list[at].confirm(&tr!(
                "Még fut egy letöltés. Ha kilépsz, félbeszakad.\n\nKilépsz?",
                "A download is still running. If you quit, it will be cut off.\n\nQuit?"
            ))
    }

    /// Unlike closing them one by one, this keeps all windows for the next start.
    fn quit(&mut self, at: usize) -> Result<()> {
        if self.may_quit(at) { self.leave(at) } else { Ok(()) }
    }

    /// The installer waits until this program has ended, and then starts the new one.
    fn update(&mut self, at: usize, setup: &Path) -> Result<()> {
        self.list[at].common.updating = false;
        if !self.may_quit(at) {
            return self.list[at].sync();
        }
        Command::new(setup).arg(UPDATE).spawn()?;
        self.leave(at)
    }

    fn leave(&mut self, at: usize) -> Result<()> {
        let saved = self.list.iter().try_for_each(Browser::save_session);
        self.list[at].save_report();
        self.list.clear();
        saved
    }

    fn close(&mut self, at: usize) -> Result<()> {
        if self.list.len() == 1 && !self.may_quit(at) {
            // It may have been the last tab that was closed.
            let empty = self.list[at].tabs.active().is_none();
            return if empty { self.list[at].open_tab(crate::BLANK) } else { Ok(()) };
        }
        let mut browser = self.list.remove(at);
        browser.save_report();
        if self.list.is_empty() && browser.tabs.active().is_some() {
            browser.save_session()?; // it may have been moved
        }
        if !self.list.is_empty() {
            for (id, view) in browser.views.drain() {
                browser.common.downloads.borrow_mut().keep(id, view)?;
            }
        }
        if self.carried.as_ref().is_some_and(|carried| carried.window == browser.number()) {
            self.carried = None;
        }
        // The tabs of the last window come back at the next start.
        if self.list.is_empty() { Ok(()) } else { browser.forget_session() }
    }

    fn come_forward(&self, window: u32) -> Result<()> {
        let Some(at) = self.find(window) else { return Ok(()) };
        self.list[at].window.set_focus();
        self.list[at].focus_page()
    }

    /// Gives a tab a window of its own and returns the number of that.
    fn tear(
        &mut self,
        target: &EventLoopWindowTarget<Posted>,
        at: usize,
        id: TabId,
        place: PhysicalPosition<i32>,
    ) -> Result<u32> {
        let place = Place { x: place.x, y: place.y, maximised: false, ..self.list[at].place() };
        let mut new = self.list[at].sibling(target, Some(place))?;
        let number = new.number();
        if let Some(tab) = self.list[at].give_away(id)? {
            new.take_in(tab)?;
        }
        self.list.push(new);
        Ok(number)
    }

    /// Moves a tab to the end of another window. Its old window goes with its last tab.
    fn join(&mut self, from: u32, id: TabId, to: u32) -> Result<()> {
        let (Some(from), Some(to)) = (self.find(from), self.find(to)) else { return Ok(()) };
        if let Some(tab) = self.list[from].give_away(id)? {
            self.list[to].take_in(tab)?;
        }
        if self.list[from].tabs.active().is_none() { self.close(from) } else { Ok(()) }
    }

    /// The mouse moved with a tab that has left its strip.
    fn carry(
        &mut self,
        target: &EventLoopWindowTarget<Posted>,
        at: usize,
        id: TabId,
        mouse: (f64, f64),
    ) -> Result<()> {
        let source = &self.list[at];
        let scale = source.window.scale_factor();
        let mut point = POINT::default();
        // SAFETY: the pointer is a valid local. Windows keeps the place of the mouse to itself on a
        // desktop that is not in front; then what our view saw has to do.
        if unsafe { GetCursorPos(&mut point) }.is_err() {
            let corner = source.window.inner_position()?;
            point = POINT { x: corner.x + (mouse.0 * scale) as i32, y: corner.y + (mouse.1 * scale) as i32 };
        }
        if self.carried.is_none() {
            if source.tabs.get(id).is_none() {
                return Ok(());
            }
            let window = if source.tabs.iter().count() > 1 {
                let place = PhysicalPosition::new(point.x - (GRAB * scale) as i32, point.y);
                self.tear(target, at, id, place)?
            } else {
                source.window.set_maximized(false);
                source.number()
            };
            self.carried = Some(Carried { window, over: None });
        }
        let Some(carried) = &self.carried else { return Ok(()) };
        let (window, before) = (carried.window, carried.over);
        let Some(browser) = self.find(window).map(|at| &self.list[at]) else { return Ok(()) };

        // By the middle of its strip. The frame that Windows adds is not part of the view.
        let (outer, inner) = (browser.window.outer_position()?, browser.window.inner_position()?);
        let (x, y) = browser.grip();
        browser.window.set_outer_position(PhysicalPosition::new(
            point.x - x - (inner.x - outer.x),
            point.y - y - (inner.y - outer.y),
        ));

        // ponytail: only knows our own windows; one that another program covers takes the tab too
        let under = self.list.iter().rev().find(|other| other.number() != window && other.covers(point));
        let over = under.filter(|other| other.strip_covers(point));
        let place = over.map_or(HWND_TOP, |other| HWND(other.window.hwnd() as *mut _));
        // Behind the other window, so that its strip can show where the tab will go.
        // SAFETY: both windows are ours.
        unsafe {
            let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
            SetWindowPos(HWND(browser.window.hwnd() as *mut _), Some(place), 0, 0, 0, 0, flags)?;
        }
        if let Some(other) = over {
            other.mark_place(point)?;
        }
        let over = over.map(Browser::number);
        if let Some(left) = before.filter(|_| before != over).and_then(|left| self.find(left)) {
            self.list[left].ui.evaluate_script("window.markPlace?.(null)")?;
        }
        if let Some(carried) = &mut self.carried {
            carried.over = over;
        }
        Ok(())
    }

    fn put_down(&mut self) -> Result<()> {
        let Some(Carried { window, over }) = self.carried.take() else { return Ok(()) };
        let Some(other) = over else { return self.come_forward(window) };
        let tab = self.find(window).and_then(|at| Some(self.list[at].tabs.active()?.id));
        if let Some(id) = tab {
            self.join(window, id, other)?;
            if let Some(at) = self.find(other) {
                let script = format!("window.dropTab?.({})", serde_json::to_string(&id)?);
                self.list[at].ui.evaluate_script(&script)?;
            }
        }
        self.come_forward(other)
    }
}

impl Browser {
    /// Where on the window the mouse holds it: in the middle of its row or column of tabs.
    fn grip(&self) -> (i32, i32) {
        let (x, y) = if self.side() > 0.0 {
            (self.side() / 2.0, self.bars_height() + 24.0)
        } else {
            (GRAB, self.bars_height() - 22.0)
        };
        (self.scaled(x) as i32, self.scaled(y) as i32)
    }

    fn covers(&self, point: POINT) -> bool {
        let (Ok(corner), size) = (self.window.inner_position(), self.window.inner_size()) else {
            return false;
        };
        !self.minimised
            && (0..size.width as i32).contains(&(point.x - corner.x))
            && (0..size.height as i32).contains(&(point.y - corner.y))
    }

    fn strip_covers(&self, point: POINT) -> bool {
        let (side, bottom) = (self.scaled(self.side()) as i32, self.scaled(self.bars_height()) as i32);
        !self.fullscreen
            && self.window.inner_position().is_ok_and(|corner| {
                if side > 0 { point.x - corner.x < side } else { point.y - corner.y < bottom }
            })
    }

    fn mark_place(&self, point: POINT) -> Result<()> {
        let (corner, scale) = (self.window.inner_position()?, self.window.scale_factor());
        let (x, y) = (f64::from(point.x - corner.x) / scale, f64::from(point.y - corner.y) / scale);
        Ok(self.ui.evaluate_script(&format!("window.markPlace?.({x}, {y})"))?)
    }
}
