// Starts a local site and the real browser, and drives it over the DevTools protocol.
import { execFile, execFileSync, spawn } from 'node:child_process'
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { createServer } from 'node:http'
import { tmpdir } from 'node:os'
import { join } from 'node:path'

process.env.MORAY_LANGUAGE ??= 'hu' // the tests know the Hungarian texts, on a Windows of any language

export const sleep = ms => new Promise(done => setTimeout(done, ms))
export const step = name => console.log('ok', name)

export async function until(what, check, seconds = 15) {
  let last
  for (const end = Date.now() + seconds * 1000; Date.now() < end; await sleep(100)) {
    try { if ((last = await check())) return last } catch (error) { last = error }
  }
  throw new Error(`timed out: ${what} (last: ${last})`)
}

// Presses the first button (Yes or OK) of the program's next message box and returns its text.
export const answer = pid => new Promise((done, fail) => execFile('powershell', ['-NoProfile', '-Command', `
  [Console]::OutputEncoding = [Text.Encoding]::UTF8
  Add-Type @'
  using System; using System.Text; using System.Runtime.InteropServices;
  public static class D {
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr p, IntPtr a, string c, string t);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] public static extern bool IsWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  }
'@
  for ($i = 0; $i -lt 100; $i++) {
    $h = [IntPtr]::Zero
    while (($h = [D]::FindWindowEx([IntPtr]::Zero, $h, '#32770', 'Moray')) -ne [IntPtr]::Zero) {
      $owner = 0; [void][D]::GetWindowThreadProcessId($h, [ref]$owner)
      if ($owner -ne ${pid}) { continue }
      if (-not [D]::IsWindowVisible($h)) { continue }
      $text = ''; $c = [IntPtr]::Zero
      while (($c = [D]::FindWindowEx($h, $c, 'Static', [NullString]::Value)) -ne [IntPtr]::Zero) {
        $s = New-Object Text.StringBuilder 2000; [void][D]::GetWindowText($c, $s, 2000); $text += $s }
      # On a busy computer the button may not be there or not react yet, so press until the box is gone.
      for (; $i -lt 100 -and [D]::IsWindow($h); $i++) {
        $button = [D]::FindWindowEx($h, [IntPtr]::Zero, 'Button', [NullString]::Value)
        if ($button -ne [IntPtr]::Zero) { [void][D]::PostMessage($button, 0xF5, [IntPtr]::Zero, [IntPtr]::Zero) }
        Start-Sleep -Milliseconds 100
      }
      if ([D]::IsWindow($h)) { exit 1 }
      Write-Output $text; exit 0
    }
    Start-Sleep -Milliseconds 100
  }
  exit 1`], (error, out) => error ? fail(new Error('no dialog')) : done(out.trim())))

// Types a path into the open file dialog of the program (or of one of several, as an array), and presses its first button.
export const giveFile = (pid, path) => new Promise((done, fail) => execFile('powershell', ['-NoProfile', '-Command', `
  Add-Type @'
  using System; using System.Text; using System.Runtime.InteropServices;
  public static class F {
    public delegate bool Each(IntPtr h, IntPtr l);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr p, IntPtr a, string c, string t);
    [DllImport("user32.dll")] public static extern bool EnumChildWindows(IntPtr p, Each e, IntPtr l);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetClassName(IntPtr h, StringBuilder s, int n);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr h, uint m, IntPtr w, string l);
    [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr h, int id);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
    public static bool Give(IntPtr dialog, string path) {
      IntPtr edit = IntPtr.Zero;
      EnumChildWindows(dialog, (h, l) => { var s = new StringBuilder(64); GetClassName(h, s, 64);
        if (s.ToString() == "Edit" && IsWindowVisible(h)) { edit = h; return false; } return true; }, IntPtr.Zero);
      if (edit == IntPtr.Zero || GetDlgItem(dialog, 1) == IntPtr.Zero) return false;
      System.Threading.Thread.Sleep(500); // it fills in its own name first
      SendMessage(edit, 0xC, IntPtr.Zero, path);
      return PostMessage(GetDlgItem(dialog, 1), 0xF5, IntPtr.Zero, IntPtr.Zero);
    }
  }
'@
  for ($i = 0; $i -lt 100; $i++) {
    $h = [IntPtr]::Zero
    while (($h = [F]::FindWindowEx([IntPtr]::Zero, $h, '#32770', [NullString]::Value)) -ne [IntPtr]::Zero) {
      $owner = 0; [void][F]::GetWindowThreadProcessId($h, [ref]$owner)
      if (@(${pid}) -contains $owner -and [F]::IsWindowVisible($h) -and [F]::Give($h, '${path}')) { exit 0 }
    }
    Start-Sleep -Milliseconds 100
  }
  exit 1`], error => error ? fail(new Error('no file dialog')) : done()))

// Whether the open menu lives on the same thread as `window`. There it would hold up the browser.
export const menuShares = (pid, window) => execFileSync('powershell', ['-NoProfile', '-Command', `
  Add-Type -Name F -Namespace T -MemberDefinition '[DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr p, IntPtr a, string c, string t); [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h); [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);'
  $o = 0; $main = [T.F]::GetWindowThreadProcessId([IntPtr]${window}, [ref]$o)
  for ($i = 0; $i -lt 40; $i++) {
    $h = [IntPtr]::Zero
    while (($h = [T.F]::FindWindowEx([IntPtr]::Zero, $h, '#32768', [NullString]::Value)) -ne [IntPtr]::Zero) {
      $thread = [T.F]::GetWindowThreadProcessId($h, [ref]$o)
      if ($o -eq ${pid} -and [T.F]::IsWindowVisible($h)) { $thread -eq $main; exit 0 }
    }
    Start-Sleep -Milliseconds 100
  }
  exit 1`]).toString().trim() === 'True'

// Presses the nth item of the program's open menu, lines not counted. Not with keys: a menu without the real focus ignores them.
export const choose = (pid, nth) => new Promise((done, fail) => execFile('powershell', ['-NoProfile', '-Command', `
  Add-Type @'
  using System; using System.Runtime.InteropServices;
  public static class M {
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr p, IntPtr a, string c, string t);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] static extern IntPtr SendMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] static extern uint GetMenuState(IntPtr menu, uint row, uint how);
    public static int Row(IntPtr h, int nth) {
      IntPtr menu = SendMessage(h, 0x1E1, IntPtr.Zero, IntPtr.Zero); // MN_GETHMENU
      for (int row = 0; ; row++) if ((GetMenuState(menu, (uint)row, 0x400) & 0x800) == 0 && --nth == 0) return row; // by place, no line
    }
  }
'@
  for ($i = 0; $i -lt 40; $i++) {
    $h = [IntPtr]::Zero
    while (($h = [M]::FindWindowEx([IntPtr]::Zero, $h, '#32768', [NullString]::Value)) -ne [IntPtr]::Zero) {
      $owner = 0; [void][M]::GetWindowThreadProcessId($h, [ref]$owner)
      if ($owner -ne ${pid} -or -not [M]::IsWindowVisible($h)) { continue }
      $row = [IntPtr][M]::Row($h, ${nth})
      for ($try = 0; $try -lt 30; $try++) {
        foreach ($press in 0x1ED, 0x1EF) { [void][M]::PostMessage($h, $press, $row, [IntPtr]::Zero) } # MN_BUTTONDOWN, MN_BUTTONUP
        Start-Sleep -Milliseconds 100
        if (-not [M]::IsWindowVisible($h)) { exit 0 }
      }
      exit 1
    }
    Start-Sleep -Milliseconds 100
  }
  exit 1`], error => error ? fail(new Error('no menu')) : done()))

// The browser's own window. Windows adds invisible ones to the process, and may call one of those the main window.
export const windowOf = pid => execFileSync('powershell', ['-NoProfile', '-Command', `
  Add-Type -Name F -Namespace T -MemberDefinition '[DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr p, IntPtr a, string c, string t); [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);'
  $h = [IntPtr]::Zero
  while (($h = [T.F]::FindWindowEx([IntPtr]::Zero, $h, 'Window Class', [NullString]::Value)) -ne [IntPtr]::Zero) {
    $owner = 0; [void][T.F]::GetWindowThreadProcessId($h, [ref]$owner)
    if ($owner -eq ${pid}) { "$h"; exit 0 }
  }
  exit 1`]).toString().trim()

// Minimises (6) or restores (9) a window.
export const showWindow = (window, how) => execFileSync('powershell', ['-NoProfile', '-Command', `
  Add-Type -Name W -Namespace T -MemberDefinition '[DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int s);'
  [void][T.W]::ShowWindow([IntPtr]${window}, ${how})`])

// Presses a key for real, because the engine hands shortcuts to the program before any page sees them.
// `code` may be a list, for keys that follow each other quickly.
// Sharing the input state of the window lets us hold Ctrl and Shift there without touching the user's keyboard.
export const press = (window, code, ...held) => execFileSync('powershell', ['-NoProfile', '-Command', `
  Add-Type @'
  using System; using System.Runtime.InteropServices;
  public static class K {
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
    [DllImport("kernel32.dll")] static extern uint GetCurrentThreadId();
    [DllImport("user32.dll")] static extern bool AttachThreadInput(uint a, uint b, bool on);
    [DllImport("user32.dll")] static extern bool SetKeyboardState(byte[] keys);
    [DllImport("user32.dll")] static extern IntPtr GetFocus();
    [DllImport("user32.dll")] static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
    public static bool Press(IntPtr window, int[] all, int[] held) {
      uint p; uint thread = GetWindowThreadProcessId(window, out p), us = GetCurrentThreadId();
      if (!AttachThreadInput(us, thread, true)) return false;
      try {
        IntPtr focus = GetFocus();
        if (focus == IntPtr.Zero) return false;
        var keys = new byte[256];
        foreach (int k in held) keys[k] = 0x80;
        SetKeyboardState(keys);
        foreach (int key in all) {
          PostMessage(focus, 0x100, (IntPtr)key, (IntPtr)1);
          System.Threading.Thread.Sleep(all.Length > 1 ? 60 : 250);
          PostMessage(focus, 0x101, (IntPtr)key, unchecked((IntPtr)(int)0xC0000001));
          System.Threading.Thread.Sleep(100);
        }
        SetKeyboardState(new byte[256]);
        return true;
      } finally { AttachThreadInput(us, thread, false); }
    }
  }
'@
  if (-not [K]::Press([IntPtr]${window}, @(${code}), @(${held}))) { exit 1 }`])

// Clicks into the menu that the engine opened over a page, at a point of it.
export const clickPageMenu = (pid, x, y) => execFileSync('powershell', ['-NoProfile', '-Command', `
  Add-Type @'
  using System; using System.Runtime.InteropServices;
  public static class M {
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindowEx(IntPtr p, IntPtr a, string c, string t);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
    [DllImport("user32.dll")] static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
    public static bool Click(int[] pids, int x, int y) {
      IntPtr h = IntPtr.Zero, at = (IntPtr)(y << 16 | x);
      while ((h = FindWindowEx(IntPtr.Zero, h, "Chrome_WidgetWin_1", null)) != IntPtr.Zero) {
        uint p; GetWindowThreadProcessId(h, out p);
        if (!IsWindowVisible(h) || Array.IndexOf(pids, (int)p) < 0) continue;
        PostMessage(h, 0x200, IntPtr.Zero, at); System.Threading.Thread.Sleep(120);
        PostMessage(h, 0x201, (IntPtr)1, at); System.Threading.Thread.Sleep(120);
        PostMessage(h, 0x202, IntPtr.Zero, at);
        return true;
      }
      return false;
    }
  }
'@
  $pids = @(${pid}) + @(Get-CimInstance Win32_Process -Filter "ParentProcessId=${pid}" | ForEach-Object { [int]$_.ProcessId })
  foreach ($try in 1..20) { if ([M]::Click($pids, ${x}, ${y})) { exit 0 }; Start-Sleep -Milliseconds 200 }
  exit 1`])

export const moveWindow = (window, x, y, width, height) => execFileSync('powershell', ['-NoProfile', '-Command', `
  Add-Type -Name V -Namespace T -MemberDefinition '[DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr h, int x, int y, int w, int t, bool draw);'
  [void][T.V]::MoveWindow([IntPtr]${window}, ${x}, ${y}, ${width}, ${height}, $true)`])

export async function serve(answer) {
  const hits = []
  const site = createServer((request, response) => {
    hits.push(request.url)
    response.setHeader('content-type', 'text/html; charset=utf-8')
    answer(request, response)
  })
  await new Promise(done => site.listen(0, '127.0.0.1', done))
  const close = () => { site.close(); site.closeAllConnections() }
  return { base: `http://127.0.0.1:${site.address().port}`, hits, close }
}

export async function connect(target) {
  const socket = new WebSocket(target.webSocketDebuggerUrl)
  await new Promise((done, fail) => { socket.onopen = done; socket.onerror = fail })
  const waiting = new Map()
  let next = 0
  socket.onmessage = ({ data }) => {
    const message = JSON.parse(data)
    waiting.get(message.id)?.(message)
    waiting.delete(message.id)
  }
  // A window that closes answers nothing any more.
  const closed = { error: { message: `${target.title} has closed` } }
  socket.onclose = () => { for (const tell of waiting.values()) tell(closed) }
  const call = (method, params = {}) => new Promise((done, fail) => {
    if (socket.readyState !== WebSocket.OPEN) return fail(new Error(closed.error.message))
    waiting.set(++next, m => m.error ? fail(new Error(m.error.message)) : done(m.result))
    socket.send(JSON.stringify({ id: next, method, params }))
    setTimeout(() => fail(new Error(`no answer from ${target.title}: ${method} ${JSON.stringify(params).slice(0, 200)}`)), 20000).unref()
  })
  const run = async expression => {
    const { result, exceptionDetails } = await call('Runtime.evaluate',
      { expression, awaitPromise: true, returnByValue: true, userGesture: true })
    if (exceptionDetails) throw new Error(exceptionDetails.exception?.description ?? exceptionDetails.text)
    return result.value
  }
  return { call, run, close: () => socket.close() }
}

export async function launch(url, { port, exe = process.argv[2] ?? 'target/debug/moray.exe', filters = '', release = 'v0.0.1', env = {}, profile = mkdtempSync(join(tmpdir(), 'moray-test-')) }) {
  if (filters !== null) mkdirSync(join(profile, 'filters'), { recursive: true }) // null: download the real lists
  for (const name of filters === null ? [] : ['easylist', 'easyprivacy', 'hufilter', 'cookies']) // fresh files, so nothing is downloaded
    writeFileSync(join(profile, 'filters', name + '.txt'), '[Adblock Plus 2.0]\n' + filters)
  if (filters !== null && release) // a stored answer, so nobody asks GitHub
    writeFileSync(join(profile, 'release.json'), JSON.stringify({ tag_name: release }))
  const browser = spawn(exe, url ? [url] : [], {
    stdio: 'inherit',
    env: {
      ...process.env,
      MORAY_DATA: profile,
      WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port}`,
      ...env,
    },
  })
  const exited = new Promise(done => browser.once('exit', done))
  const targets = async () =>
    (await (await fetch(`http://127.0.0.1:${port}/json`)).json()).filter(t => t.type === 'page')
  const stop = async (keepProfile = false) => {
    browser.kill()
    await sleep(1000) // WebView2 lets go of the profile a moment after exit
    if (keepProfile) return
    try { rmSync(profile, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 }) } catch {}
  }
  try {
    const strip = await until('tab strip', async () =>
      (await targets()).find(t => t.title === 'Moray UI'))
    return { ui: await connect(strip), targets, connect, exited, stop, profile, pid: browser.pid }
  } catch (error) {
    await stop()
    throw error
  }
}
