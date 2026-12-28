// The tab strip is also the title bar.
// Usage: node tests/window.mjs [path to moray.exe]
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { choose, launch, menuShares, serve, sleep, step, until, windowOf } from './driver.mjs'

const { base, close } = await serve((request, response) => response.end('<title>page</title>'))
const browser = await launch(`${base}/`, { port: 9355 })
const { ui, exited } = browser

// What Windows sees: state, height of the frame above the content, and what is at a point of the strip.
// 2 is a title bar, 1 is content.
const look = (window, ...points) => JSON.parse(execFileSync('powershell', ['-NoProfile', '-Command', `
Add-Type @'
using System; using System.Runtime.InteropServices; public static class L {
[StructLayout(LayoutKind.Sequential)] public struct R { public int l, t, r, b; } [StructLayout(LayoutKind.Sequential)] public struct P { public int x, y; }
[DllImport("user32.dll")] public static extern bool SetProcessDPIAware(); [DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr h); [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
[DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r); [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h, ref P p);
[DllImport("user32.dll")] public static extern IntPtr ChildWindowFromPointEx(IntPtr h, P p, uint f); [DllImport("user32.dll")] public static extern bool ScreenToClient(IntPtr h, ref P p);
[DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
public static int Hit(IntPtr top, int x, int y) { var s = new P { x = x, y = y }; ClientToScreen(top, ref s); var h = top;
  for (;;) { var p = s; ScreenToClient(h, ref p); var c = ChildWindowFromPointEx(h, p, 1); if (c == IntPtr.Zero || c == h) break; h = c; }
  return (int)SendMessage(h, 0x84, IntPtr.Zero, (IntPtr)((s.y << 16) | (s.x & 0xffff))); } }
'@
[void][L]::SetProcessDPIAware(); $h = [IntPtr]${window}; $r = New-Object L+R; [void][L]::GetWindowRect($h, [ref]$r); $p = New-Object L+P; [void][L]::ClientToScreen($h, [ref]$p)
$hits = @(${points.map(([x, y]) => `[L]::Hit($h, ${x}, ${y})`).join(', ')})
ConvertTo-Json -Compress @{ zoomed = [L]::IsZoomed($h); iconic = [L]::IsIconic($h); above = $p.y - $r.t; hits = $hits }`]).toString())

try {
  await until('page', () => ui.run(`document.querySelector('.name')?.textContent === 'page'`))
  const window = windowOf(browser.pid)
  const centre = selector => ui.run(`(r => [(r.left + r.width / 2) * devicePixelRatio, (r.top + r.height / 2) * devicePixelRatio].map(Math.round))(document.querySelector('${selector}').getBoundingClientRect())`)

  // Beyond the right edge of something, or before its left one.
  const beside = (selector, by) => ui.run(`(r => [(${by} > 0 ? r.right + ${by} : r.left + ${by}) * devicePixelRatio, (r.top + r.height / 2) * devicePixelRatio].map(Math.round))(document.querySelector('${selector}').getBoundingClientRect())`)

  const seen = look(window, await beside('#forward', 12), await beside('#field', -6), await centre('.name'), await centre('#close'), await centre('#new'), await centre('#top-edge'))
  assert.ok(seen.above <= 3, `${seen.above} pixels above the strip`)
  assert.deepEqual(seen.hits, [2, 2, 1, 1, 1, 1])
  step('no title bar; the empty part of the bar moves the window, tabs and buttons do not')

  await ui.run(`$('maximise').click()`)
  await until('maximised', () => ui.run(`document.documentElement.classList.contains('maximised')`))
  assert.ok(look(window).zoomed)
  assert.equal(await ui.run(`$('maximise').title`), 'Előző méret')
  assert.equal(await ui.run(`$('close').getBoundingClientRect().top`), 0)
  await ui.run(`$('maximise').click()`)
  await until('restored', () => ui.run(`!document.documentElement.classList.contains('maximised')`))
  assert.ok(!look(window).zoomed)
  step('maximise and restore')

  const port = new URL(base).port
  const site = () => ui.run(`getComputedStyle($('site')).display === 'none' ? null : $('site').textContent`)
  const visit = async (address, shown) => {
    await ui.run(`address.value = '${address}'; $('bar').requestSubmit()`)
    await until(shown, async () => (await site()) === shown)
    assert.equal(await ui.run('address.value'), address)
  }
  await visit(`http://www.bank.localhost:${port}/login?to=other.test`, `bank.localhost:${port}`)
  await visit(`http://bank.hu.evil.localhost:${port}/`, `bank.hu.evil.localhost:${port}`)
  await visit(`http://xn--bnk-6cd.localhost:${port}/`, `xn--bnk-6cd.localhost:${port}`) // a Cyrillic letter in "bank"
  const long = 'www-my-bank-hu-'.repeat(4) + 'x'
  await visit(`http://${long}.${long}.evil.localhost:${port}/`, `${long}.${long}.evil.localhost:${port}`)
  assert.ok(await ui.run(`(([name, box]) => name.left < box.left && name.right <= box.right)([$('site').firstChild, $('site')].map(e => e.getBoundingClientRect()))`), 'the end of a long name shows')
  await ui.call('Emulation.setFocusEmulationEnabled', { enabled: true })
  await ui.run('address.focus()')
  await until('whole address', async () => (await site()) === null)
  assert.match(await ui.run('address.value'), /^http:.*evil/)
  await ui.run('address.blur()')
  await until('site again', async () => (await site()) !== null)
  // What was selected must not shine through the name: it looks the same as with nothing selected.
  // Without the line below, which the engine never draws quite the same.
  const bar = async () => (await ui.call('Page.captureScreenshot', { clip: { ...await ui.run(`(({ x, y, width, height }) => ({ x, y: y + 4, width, height: height - 8 }))($('field').getBoundingClientRect())`), scale: 1 } })).data
  for (const layout of ['compact', 'separate']) {
    await ui.run(`setChoice('layout', '${layout}'); document.querySelector('[name=layout]:checked').dispatchEvent(new Event('change', { bubbles: true }))`)
    await until(layout, () => ui.run(`!!document.querySelector('.compact') === ${layout === 'compact'}`))
    await ui.run('address.focus()')
    await until('all selected', () => ui.run('address.selectionEnd - address.selectionStart > 9'))
    // A click into the page: the whole bar loses the focus, and the address stays the active element in it.
    await ui.call('Emulation.setFocusEmulationEnabled', { enabled: false })
    await until('the name', async () => (await site()) !== null)
    await sleep(400)
    assert.equal(await ui.run('document.activeElement.id'), 'address')
    assert.ok(await ui.run('address.selectionEnd > address.selectionStart'))
    const seen = await bar()
    if (process.argv[3]) writeFileSync(join(process.argv[3], `selected-${layout}.png`), Buffer.from(seen, 'base64'))
    await ui.run('address.setSelectionRange(0, 0)')
    await sleep(200)
    assert.ok(seen === await bar(), `${layout}: the selected address shows behind the name`)
    await ui.run('address.blur()')
    await ui.call('Emulation.setFocusEmulationEnabled', { enabled: true })
  }
  step('only the real name of the site shows until the address is clicked')

  await ui.run(`$('more').click()`)
  assert.equal(menuShares(browser.pid, window), false)
  await choose(browser.pid, 19)
  await until('settings', () => ui.run(`!$('settings').hidden`))
  await ui.run(`$('settings').querySelector('.shut').click()`)
  step('the menu has a thread of its own')

  const menu = async nth => {
    for (let tries = 1; ; tries++) {
      await ui.run(`$('more').click()`)
      try { return await choose(browser.pid, nth) } catch (error) { if (tries === 3) throw error }
    }
  }
  for (const [nth, id] of [[4, 'hiding'], [12, 'watch'], [13, 'visited'], [14, 'library'], [15, 'marks'], [16, 'passwords'], [17, 'memory'], [19, 'settings']]) {
    if (id === 'settings') await menu(18) // the memory saver, which has no bar
    await menu(nth)
    await until(id, () => ui.run(`!$('${id}').hidden`))
  }
  await until('the menu turned the memory saver on', () => ui.run(`choice('saver')`))
  await ui.run(`$('settings').querySelector('.shut').click()`)
  await until('shut', () => ui.run(`$('settings').hidden`))
  step('the menu opens the bars, and each has a button to close it')

  await ui.run(`for (let i = 0; i < 60; i++) $('tabs').append($('tabs').firstChild.cloneNode(true)); 1`)
  assert.ok(await ui.run(`$('close').getBoundingClientRect().right <= innerWidth && $('forward').getBoundingClientRect().right + 12 <= $('field').getBoundingClientRect().left`))
  step('many tabs leave the window buttons and a place to grab')

  await ui.run(`$('minimise').click()`)
  await sleep(700)
  assert.ok(look(window).iconic)
  step('minimise')

  await ui.run(`$('close').click()`).catch(() => {}) // the strip goes away before it can answer
  await Promise.race([exited, sleep(5000).then(() => { throw new Error('still open') })])
  step('close')
} finally {
  await browser.stop()
  close()
}
