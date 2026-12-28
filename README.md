<img src="ui/icon.svg" width="96" alt="">

# Moray

A lightweight browser for Windows that puts background tabs to sleep. The shell is written in Rust; pages are shown by WebView2, the Chromium engine that ships with Windows and is updated by it.

The interface speaks English and Hungarian. It follows the language of Windows, or your choice in the settings.

![Moray with a Wikipedia article open](docs/pictures/separate.png)

| | |
|---|---|
| ![Start page with bookmarks, recent pages and the privacy report](docs/pictures/start.png)<br>Start page | ![Compact layout, where the tabs and the address share one row](docs/pictures/compact.png)<br>Compact layout |
| ![Two pages side by side](docs/pictures/split.png)<br>Split view | ![Every open tab as a small picture](docs/pictures/overview.png)<br>Tab overview |

## Features

**Tabs and windows**

- **Sleeping tabs:** after a minute or two in the background a tab hands most of its memory back to Windows while it goes on running. It falls asleep after 5 minutes (adjustable). After 30 minutes it gives its memory back, and reloads when you click it, at the place where you left it. Tabs that play sound, run a download or hold typed text are left alone. Minimise the window and the visible tab sleeps too. On battery, or when the computer runs short of memory, tabs fall asleep sooner; a switch in the settings turns that off.
- **Memory saver:** one switch in the … menu. Background tabs give their memory back after 3 minutes instead of 30, and reload when you click them. A reloaded tab returns to where you were on the page, but loses the way back. Tabs that play sound, run a download or hold typed text are left alone.
- **Three layouts:** *Separate* keeps the tabs in a row of their own under the address. *Compact* puts everything in one row, where the active tab is the address bar. *Vertical* puts the tabs in a column on the left, with icons only or with titles.
- **Several windows:** drag a tab out of the strip to give it its own window, or onto the strip of another window to move it there. The page does not reload.
- **Windows come back:** after a restart each window has its tabs, place and size again. To close them all at once, choose Exit in the … menu; if you close them one by one, only the last one returns.
- **Tab groups:** named groups, such as Work and School. The strip shows one group at a time.
- **Split view:** two tabs side by side, with a line between them that you can drag. Right-click a tab, or use the menu.
- **Quick view:** Shift+click opens a link in a page that floats over the one you are reading. Esc closes it, and a button turns it into a tab.
- **Quick search:** press Ctrl twice to find a tab, a bookmark, a visited page or a command, such as “mute all tabs”.
- **Page only:** F11 hides the bar. It comes back while the mouse is at the top.
- **Tab overview:** every tab as a small picture, with search (Ctrl+Shift+A).
- **Tab tools:** pin, duplicate, mute, reorder, arrange by website, and close the others or those to the right.
- **Memory list:** shows how much memory each tab uses, and puts one to sleep with a click.
- **Sites as apps:** give a site its own window, icon and place in the Start menu.
- **Session restore** after a restart or a crash. If the engine itself crashes, Moray starts again with your tabs.

**Privacy**

- **Ad blocking:** Brave's filter engine with EasyList, EasyPrivacy and the Hungarian hufilter list. It also removes YouTube's video ads. The shield switches it off for a site.
- **No cookie questions:** the windows that ask about cookies are hidden with the EasyList Cookie list; nothing is accepted. A switch in the settings brings them back. Sites that only let you in if you accept or pay still ask.
- **Tracking protection:** other sites embedded in a page neither get nor leave cookies, and tracking codes (`utm_…`, `fbclid`, `gclid` and the like) are cut from links.
- **Privacy report:** what was stopped on this page and which company it belonged to, with a 30-day summary on the start page.
- **Global Privacy Control:** tells every site not to sell or share your data. Not every site obeys.
- **Private window:** keeps no history, and forgets cookies and logins when closed. Ad blocking works there too.
- **Forget one site:** if a page stays empty or broken, delete what that site has stored. You stay logged in everywhere else.
- **Element hiding:** click an annoying box and it stays away from that site. You can bring it back at any time. Hiding one of a site's windows leaves its other windows, such as the login, alone.
- **Site permissions:** the settings list which sites may use the camera, the microphone, your location or notifications, and take it back with a click.
- **No pop-ups:** a new window opens only after a click.

**Everyday use**

- **Passwords:** offers to save a login, and offers it again on the site's login page, also when the form is in an embedded frame; the bar then names the site that gets it. It fills in only when you click. All logins can be viewed, searched and deleted in the settings. Imports and exports the CSV format of Chrome, Edge and Firefox.
- **Backup:** bookmarks, reading list, highlights, passwords and settings in one file that is locked with a password (AES-256). Restoring adds to what you have; only the settings are replaced. History, open tabs and site logins are not in it.
- **Report a problem:** Settings → About puts the versions of Moray, the engine and Windows into a text that you can complete, copy and send to whoever you like. Moray itself sends nothing.
- **Downloads:** a button with the progress, and a list to pause, resume, stop, open or show a file. Downloads go on after their tab is closed.
- **Bookmarks and history:** searched from the address bar, each with a page of its own. Bookmarks go into folders, in the order and with the names you like. Chrome's bookmarks can be brought over with one click. History is kept for 90 days.
- **Highlights and notes:** select text on a page, right-click and choose Highlight. The colour is there again when you return, and a page of its own lists every passage with your notes. They are stored on your computer only.
- **Media control:** a button lists the tabs that play something, to pause, skip or mute them from anywhere.
- **Tell me when it changes:** click a price or any part of a page, or choose all of it. Moray looks at it once a day while it runs, and tells you when it is different. Nothing is sent anywhere else.
- **Reader view** with the size and kind of letters and the background you like.
- **Pull to refresh:** pull on with the touchpad at the top of a page to load it again. It can be switched off.
- **Reading list, picture in picture,** and **full-page screenshots.**
- **Start page** with your own background, bookmarks, watched pages, recently closed tabs and recent pages. You choose which parts are shown.
- **Extensions:** add one from a .zip or .crx file in the settings. See the limits below.
- **Search engines:** Google, DuckDuckGo, Bing or Brave.
- **Shortcuts of your own:** change them in the settings.
- **Dark mode for every page:** turns light sites dark too. It is off by default, and a site can be left out from the menu.
- **Light and dark theme,** and a top bar that can take on the colour of the site.

| Shortcut | |
|---|---|
| Ctrl+T, Ctrl+W | new tab, close tab |
| Ctrl+N | private window |
| Ctrl+Shift+T | reopen a closed tab |
| Ctrl+Tab, Ctrl+Shift+Tab | next, previous tab |
| Ctrl+1–8, Ctrl+9 | go to that tab, the last tab |
| Ctrl+Shift+A | tab overview |
| Ctrl++, Ctrl+-, Ctrl+0 | zoom in, zoom out, normal size |
| Ctrl+L | address bar |
| Ctrl+D | bookmark |
| Ctrl+H | history |
| Ctrl+J | downloads |
| Ctrl+P | print |
| Ctrl+Shift+O | bookmarks |
| Ctrl+F | find in page |
| Ctrl twice | quick search |
| Shift+click | quick view |
| F11 | page only |

### Extensions

The engine runs most extensions made for Chrome, but not everything works:

- An extension has no button beside the address bar. Its panel opens in a tab from the settings, and it cannot tell which page you were on.
- It does not update by itself. Add the newer file the same way; its settings stay.
- Extensions do not run in private windows.
- Moray refuses extensions that ask for the `debugger` permission, because they could reach your saved passwords.

A small one takes about 25 MB of memory.

## Memory

Ten real pages, private memory, 24 December 2026:

| | |
|---|---:|
| Chrome | 2017 MB |
| Moray, every tab awake | 2070 MB |
| Moray, 9 tabs asleep | 1715 MB |
| Moray, 8 tabs released | 650 MB |

This is a single measurement with shortened sleep times (25 and 50 seconds). Chrome was measured after half a minute, before its own memory saver had set in. To repeat it: `node tests/ram.mjs`.

## Install

Download `moray-setup.exe` from the [releases](https://github.com/horvathbarnabas05-design/Moray/releases) and run it. It installs for your user only (`%LOCALAPPDATA%\Programs\Moray`), needs no administrator rights, and adds Moray to the Start menu. Later versions install with one click from the tab strip; versions up to 0.3.5 have to be updated by running the new file.

The program is not digitally signed, so Windows may warn you about the downloaded file.

To remove it, use Windows Settings → Apps. Your browsing data stays.

## Build

You need Windows 10 or 11, [Rust](https://rustup.rs) 1.92 or newer, and the Visual Studio C++ Build Tools.

```powershell
cargo build --release
```

The program is `target\release\moray.exe`. The installer is the same file under another name:

```powershell
Copy-Item target\release\moray.exe target\release\moray-setup.exe
```

## Tests

```powershell
cargo test
cargo build
node tests/smoke.mjs
```

The other tests in the `tests` folder run the same way. They drive the real browser with a temporary profile, and need Node.js 22 or newer.

## Your data

Everything stays on your computer, in `%LOCALAPPDATA%\Moray`. On its own, the browser downloads the filter lists and asks GitHub at most once an hour whether there is a new version. It also opens the pages you asked it to watch, once a day.

Microsoft SmartScreen guards against dangerous pages. It may send some of the addresses you open to Microsoft for checking.

Passwords are encrypted by Windows for your user account (DPAPI). Anyone who can use your computer while you are signed in can view them in the settings. History and bookmarks are not encrypted. An exported CSV file holds readable passwords, so delete it after use.

## Limits

- There is no sync. Updates are never installed without asking: when a new version is out, a button in the tab strip downloads it, checks its signature, replaces the program and brings your tabs back. A copy that was not installed gets the download page instead.
- A reloaded tab finds its place again only if the page itself scrolls. A site that scrolls a box of its own, as many mail and chat pages do, starts at the top of it.
- Reader view finds the article by its paragraphs, so it may miss parts of an unusual page.
- The media list shows the tabs of its own window. Previous and next work where the site supports them.
- A highlight is found by its words, so it goes missing if the site rewrites that passage. Text inside embedded frames cannot be highlighted.
- A hidden element can come back if the site renames its parts on every visit.
- When YouTube changes its ads, the filter has to follow. Paid content that looks like an article is not always hidden.
- Blocking the cookies of embedded sites relies on an undocumented WebView2 setting. If an engine update changes it, `node tests/privacy.mjs` will tell.
- Separate pop-up windows have no ad blocking.
- Login forms in a frame within another frame are not recognised, nor those that a site hides in its own components (shadow DOM).

## Licence

[MIT](LICENSE). Dependencies have their own licences, among them [adblock-rust](https://github.com/brave/adblock-rust) under MPL-2.0.

The pictures show the Wikipedia article [Moray eel](https://en.wikipedia.org/wiki/Moray_eel) (CC BY-SA 4.0) with a [photo](https://commons.wikimedia.org/wiki/File:Moray_eel.jpg) by Mstroeck (CC BY-SA 3.0). Other sites in them belong to their owners; the map is © OpenStreetMap contributors.
