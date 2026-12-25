// The shortcuts work, can be changed in the settings, and are remembered.
// Usage: node tests/keys.mjs [path to moray.exe] [folder for pictures]
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { existsSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { launch, serve, sleep, step, until, windowOf } from './driver.mjs'

// Presses a key for real, because the engine hands shortcuts to the program before any page sees them.
// Sharing the input state of the window lets us hold Ctrl and Shift there without touching the user's keyboard.
const press = (window, code, ...held) => execFileSync('powershell', ['-NoProfile', '-Command', `
  Add-Type @'
  using System; using System.Runtime.InteropServices;
  public static class K {
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
    [DllImport("kernel32.dll")] static extern uint GetCurrentThreadId();
    [DllImport("user32.dll")] static extern bool AttachThreadInput(uint a, uint b, bool on);
    [DllImport("user32.dll")] static extern bool SetKeyboardState(byte[] keys);
    [DllImport("user32.dll")] static extern IntPtr GetFocus();
    [DllImport("user32.dll")] static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
    public static bool Press(IntPtr window, int key, int[] held) {
      uint p; uint thread = GetWindowThreadProcessId(window, out p), us = GetCurrentThreadId();
      if (!AttachThreadInput(us, thread, true)) return false;
      try {
        IntPtr focus = GetFocus();
        if (focus == IntPtr.Zero) return false;
        var keys = new byte[256];
        foreach (int k in held) keys[k] = 0x80;
        SetKeyboardState(keys);
        PostMessage(focus, 0x100, (IntPtr)key, (IntPtr)1);
        System.Threading.Thread.Sleep(250);
        PostMessage(focus, 0x101, (IntPtr)key, unchecked((IntPtr)(int)0xC0000001));
        System.Threading.Thread.Sleep(100);
        SetKeyboardState(new byte[256]);
        return true;
      } finally { AttachThreadInput(us, thread, false); }
    }
  }
'@
  if (-not [K]::Press([IntPtr]${window}, ${code}, @(${held}))) { exit 1 }`])
const CTRL = 0x11, SHIFT = 0x10, code = letter => letter.charCodeAt(0), F = n => 0x6f + n

const { base, close } = await serve((request, response) => response.end('<title>Page</title><input autofocus>'))
let browser = await launch(`${base}/`, { port: 9489 })
try {
  let { ui, profile } = browser
  let window = windowOf(browser.pid)
  const key = name => ui.run(`$('key-rows').querySelector('[data-action="${name}"] .key').textContent`)
  const click = (name, button) => ui.run(`$('key-rows').querySelector('[data-action="${name}"] ${button}').click()`)
  const note = () => ui.run(`$('key-note').textContent`)
  const tabs = () => ui.run(`document.querySelectorAll('.tab').length`)
  const settings = open => until(`settings ${open}`, () => ui.run(`$('settings').hidden === ${!open}`))
  const showKeys = async () => {
    await ui.run(`send('toggle_settings')`)
    await settings(true)
    await ui.run(`[...$('topics').children].find(topic => topic.textContent === 'Billentyűk').click()`)
  }
  await until('page', async () => await tabs() === 1 && ui.run(`!!keys.new_tab`))

  press(window, code('T'), CTRL)
  await until('Ctrl+T', async () => await tabs() === 2)
  press(window, code('W'), CTRL)
  await until('Ctrl+W', async () => await tabs() === 1)
  press(window, code('H'), CTRL)
  await until('Ctrl+H', () => ui.run(`!$('visited').hidden`))
  press(window, code('O'), CTRL, SHIFT)
  await until('Ctrl+Shift+O', () => ui.run(`!$('library').hidden`))
  step('the shortcuts work as they come')

  await showKeys()
  assert.equal(await key('new_tab'), 'Ctrl+T')
  assert.equal(await key('reader'), 'nincs')
  if (process.argv[3]) writeFileSync(join(process.argv[3], 'keys.png'), Buffer.from((await ui.call('Page.captureScreenshot')).data, 'base64'))
  await click('settings', '.key')
  await until('waiting', async () => await key('settings') === 'Nyomd le…')
  press(window, code('C'), CTRL)
  await until('refused', async () => (await note()).startsWith('Ez nem lehet'))
  assert.equal(await key('settings'), 'Nyomd le…')
  press(window, F(2))
  await until('F2', async () => await key('settings') === 'F2')
  press(window, F(2))
  await settings(false)
  step('an action gets a key, but not that of copying')

  await showKeys()
  await click('history', '.key')
  await until('waiting', async () => await key('history') === 'Nyomd le…')
  press(window, code('T'), CTRL)
  await until('taken over', async () => await key('history') === 'Ctrl+T' && await key('new_tab') === 'nincs')
  assert.match(await note(), /^Ez eddig a következőé volt: Új lap\./)
  assert.equal(await tabs(), 1)
  assert.equal(await ui.run(`$('new').title.split('\\n')[0]`), 'Új lap')
  await click('bookmark', '.tool')
  await until('dropped', async () => await key('bookmark') === 'nincs')
  await click('overview', '.key')
  await until('waiting', async () => await key('overview') === 'Nyomd le…')
  for (const type of ['keyDown', 'keyUp']) await ui.call('Input.dispatchKeyEvent', { type, key: 'Escape', code: 'Escape', windowsVirtualKeyCode: 27 })
  await until('given up', async () => await key('overview') === 'Ctrl+Shift+A')
  await settings(true)
  assert.deepEqual(JSON.parse(readFileSync(join(profile, 'keys.json'))), { bookmark: null, history: 'Ctrl+T', new_tab: null, settings: 'F2' })
  step('a key belongs to one action, can be dropped, and Escape gives up')

  await browser.stop(true)
  await sleep(500)
  browser = await launch(`${base}/`, { port: 9489, profile })
  ;({ ui } = browser)
  window = windowOf(browser.pid)
  await until('page', async () => await tabs() > 0 && ui.run(`!!keys.history`))
  const before = await tabs()
  press(window, code('T'), CTRL)
  await until('history', () => ui.run(`!$('visited').hidden`))
  assert.equal(await tabs(), before)
  await showKeys()
  await ui.run(`$('reset-keys').click()`)
  await until('restored', async () => await key('new_tab') === 'Ctrl+T' && await key('history') === 'Ctrl+H' && await key('settings') === 'nincs')
  assert.ok(existsSync(join(profile, 'keys.json')))
  press(window, code('T'), CTRL)
  await until('Ctrl+T', async () => await tabs() === before + 1)
  step('the choice is remembered, and ours can be restored')
} finally {
  await browser.stop()
  close()
}
