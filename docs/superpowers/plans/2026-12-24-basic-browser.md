# Basic browser: implementation plan

**Goal:** a usable multi-tab browser window (step 2 of `docs/plan.md`).
**Execution:** native, in one session. **Spec:** `docs/plan.md`.

**Architecture:** one tao window; one WebView2 for the tab strip and address bar
(`ui/index.html`), one per tab, all sharing one environment. Every WebView2
callback only posts a `UserEvent`; the event loop alone changes state, so COM
callbacks never re-enter it.

## Constraints

- Rust 2024, `rust-version = "1.92"`, wry 0.58, tao 0.38, Windows only.
- Only the UI webview has an IPC handler, and it can never navigate away.
- User agent stays the WebView2 default. SmartScreen stays on.
- Profile lives in `%LOCALAPPDATA%\Hellbender`; `HELLBENDER_DATA` overrides it.

## Decisions

- Downloads and permission prompts: WebView2's built-in UI, no code.
- `window.open` with a size becomes a real popup (sign-in flows need
  `window.opener`); any other new window becomes a tab.
- Closing the last tab closes the browser. Search engine: Google.

## Tasks

1. `src/address.rs`: `resolve(input: &str) -> Option<String>`. Unit tests:
   `example.com` → https; `localhost:3000` → http; `rust lang` → search;
   `c++ & rust` is encoded; `javascript:alert(1)` → search; blank → `None`.
2. `src/tabs.rs`: `Tabs::{open, close, activate, cycle, active, get_mut, iter}`.
   Unit tests: closing the active tab picks the right neighbour, else the left;
   closing a background tab keeps the active one; last close leaves no active
   tab; cycling wraps both ways; stale ids are ignored.
3. `src/main.rs`, `ui/index.html`: window, layout, tab views, address bar,
   back/forward/reload, fullscreen, Ctrl+T/W/L/Tab/Shift+Tab.
4. `tests/smoke.mjs`: drives the real program over the DevTools protocol.

## Review focus

- Page title containing HTML or script → shown as plain text (smoke test).
- Address changes without a page load (YouTube) → address bar follows (smoke test).
- Late event for a closed tab → ignored (unit test on stale ids).
- Minimising the window (size 0) → layout is skipped.
- Typing in the address bar while the page updates → typed text survives (smoke test).
