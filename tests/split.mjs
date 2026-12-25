// Two tabs side by side: their places, the line between them, which one is active, and that both stay awake.
// Usage: node tests/split.mjs [path to moray.exe] [folder for pictures]
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { choose, launch, serve, sleep, step, until, windowOf } from './driver.mjs'

// Clicks into the page whose left edge is the furthest to the right.
const clickRight = window => execFileSync('powershell', ['-NoProfile', '-Command', `
  Add-Type @'
  using System; using System.Text; using System.Runtime.InteropServices;
  public static class C {
    public delegate bool Each(IntPtr h, IntPtr l);
    public struct R { public int l, t, r, b; }
    [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr p, Each e, IntPtr l);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out R r);
    [DllImport("user32.dll")] static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
    public static bool Click(IntPtr window) {
      IntPtr best = IntPtr.Zero; int left = -99999;
      EnumChildWindows(window, (h, l) => { var s = new StringBuilder(64); GetClassName(h, s, 64); R r; GetWindowRect(h, out r);
        if (s.ToString() == "Chrome_RenderWidgetHostHWND" && IsWindowVisible(h) && r.l > left) { left = r.l; best = h; } return true; }, IntPtr.Zero);
      if (best == IntPtr.Zero) return false;
      IntPtr at = (IntPtr)(200 << 16 | 100);
      PostMessage(best, 0x200, IntPtr.Zero, at); PostMessage(best, 0x201, (IntPtr)1, at); PostMessage(best, 0x202, IntPtr.Zero, at);
      return true;
    }
  }
'@
  if (-not [C]::Click([IntPtr]${window})) { exit 1 }`])

const { base, close } = await serve((request, response) => response.end(`<title>${request.url.slice(1)}</title><body style="background:#cde">${request.url}`))
const browser = await launch(`${base}/a`, { port: 9490, env: { MORAY_REST: '2,6' } })
const { ui, pid } = browser
try {
  const window = windowOf(pid)
  const open = async name => {
    await ui.run(`$('new').click()`)
    await until('new tab', () => ui.run(`url === ''`))
    await ui.run(`address.value = '${base}/${name}'; $('bar').requestSubmit()`)
    await until(name, async () => await active() === name)
  }
  const active = () => ui.run(`document.querySelector('.tab.active .name')?.textContent`)
  const together = () => ui.run(`[...document.querySelectorAll('.tab.together .name')].map(name => name.textContent).join()`)
  const isSplit = () => ui.run(`!$('split').hidden`)
  const page = async name => browser.connect((await browser.targets()).find(target => target.url === `${base}/${name}`))
  const place = tab => tab.run(`[document.visibilityState, innerWidth, innerHeight, screenX]`)
  const menu = async (name, nth) => {
    for (let tries = 1; ; tries++) {
      await ui.run(`[...document.querySelectorAll('.tab')].find(tab => tab.textContent === '${name}').dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }))`)
      try { return await choose(pid, nth) } catch (error) { if (tries === 3) throw error }
    }
  }
  await until('a', async () => await active() === 'a')
  await open('b')
  await open('c')
  const whole = await ui.run('innerWidth')

  await menu('a', 10)
  await until('split', isSplit)
  assert.deepEqual([await active(), await together()], ['c', 'a,c'])
  const [a, c] = [await page('a'), await page('c')]
  const half = (whole - 8) / 2
  await until('halves', async () => (await place(a))[1] === half && (await place(c))[1] === half)
  assert.deepEqual([(await place(a))[0], (await place(c))[0]], ['visible', 'visible'])
  const top = await ui.run(`$('split').getBoundingClientRect().top`)
  assert.equal((await place(a))[2], await ui.run('innerHeight') - top - 2)
  assert.deepEqual(await ui.run(`(({ left, width, bottom }) => [left, width, bottom === innerHeight])($('divider').getBoundingClientRect())`), [half, 8, true])
  if (process.argv[3]) writeFileSync(join(process.argv[3], 'split.png'), Buffer.from((await ui.call('Page.captureScreenshot')).data, 'base64'))
  step('two tabs share the window')

  clickRight(window)
  await until('a is active', async () => await active() === 'a')
  assert.equal(await ui.run('url'), `${base}/a`)
  assert.ok(await ui.run(`$('split').classList.contains('right')`))
  assert.ok(await isSplit())
  step('a click into a page makes its tab the active one')

  const mouse = (type, x) => ui.call('Input.dispatchMouseEvent', { type, x, y: top + 100, button: 'left', buttons: type === 'mouseReleased' ? 0 : 1, clickCount: 1 })
  await mouse('mousePressed', half + 4)
  for (const x of [500, 400, 300]) await mouse('mouseMoved', x)
  await mouse('mouseReleased', 300)
  await until('narrow', async () => (await place(c))[1] === 296)
  assert.equal((await place(a))[1], whole - 8 - 296)
  await ui.run(`$('divider').dispatchEvent(new MouseEvent('dblclick'))`)
  await until('halves', async () => (await place(c))[1] === half)
  await ui.run(`for (let i = 0; i < 20; i++) $('divider').dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowLeft' }))`)
  await until('a fifth', async () => (await place(c))[1] === Math.round((whole - 8) / 5))
  step('the line is moved with the mouse and the keyboard, within limits')

  await until('b sleeps', () => ui.run(`!!document.querySelector('.tab.asleep')`), 20)
  await sleep(3000)
  assert.equal(await ui.run(`[...document.querySelectorAll('.tab')].filter(tab => !/asleep|released/.test(tab.className)).length`), 2)
  assert.equal(await c.run('1 + 1'), 2)
  step('both stay awake while another one sleeps')

  const go = name => ui.run(`[...document.querySelectorAll('.tab')].find(tab => tab.textContent === '${name}').click()`)
  await go('b')
  await until('b alone', async () => await active() === 'b' && !await isSplit())
  await until('whole', async () => (await place(await page('b')))[1] === whole)
  assert.equal(await together(), 'a,c')
  await go('c')
  await until('back', async () => await isSplit() && await active() === 'c')
  await ui.run(`send('toggle_settings')`)
  await until('settings', () => ui.run(`!$('settings').hidden && innerHeight > 400`))
  await ui.run(`send('toggle_settings')`)
  await until('pages again', async () => await ui.run(`$('settings').hidden`) && await isSplit())
  clickRight(window) // reaches the page only if it lies on top again
  await until('a is active', async () => await active() === 'a')
  step('another tab shows alone, and the two come back together')

  await ui.run(`send('toggle_split')`)
  await until('ended', async () => !await isSplit() && await together() === '')
  await until('whole', async () => (await place(a))[1] === whole)
  await ui.run(`send('toggle_split')`)
  await until('with the last one', async () => await isSplit() && await together() === 'a,c')
  await ui.run(`send('close', { id: Number(document.querySelector('.tab.active').dataset.id) })`)
  await until('one is left', async () => !await isSplit() && await together() === '' && (await ui.run(`document.querySelectorAll('.tab').length`)) === 2)
  step('it ends from the menu, and when one of the two closes')
} finally {
  await browser.stop()
  close()
}
