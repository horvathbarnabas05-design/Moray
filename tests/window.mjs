// The tab strip is also the title bar.
// Usage: node tests/window.mjs [path to hellbender.exe]
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { launch, serve, sleep, step, until, windowOf } from './driver.mjs'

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

  const seen = look(window, await centre('#space'), await centre('#logo'), await centre('.name'), await centre('#close'))
  assert.ok(seen.above <= 3, `${seen.above} pixels above the strip`)
  assert.deepEqual(seen.hits, [2, 2, 1, 1])
  step('no title bar; the empty part of the strip moves the window, tabs and buttons do not')

  await ui.run(`$('maximise').click()`)
  await until('maximised', () => ui.run(`document.documentElement.classList.contains('maximised')`))
  assert.ok(look(window).zoomed)
  assert.equal(await ui.run(`$('maximise').title`), 'Előző méret')
  assert.equal(await ui.run(`document.querySelector('.tab').getBoundingClientRect().top`), 0)
  await ui.run(`$('maximise').click()`)
  await until('restored', () => ui.run(`!document.documentElement.classList.contains('maximised')`))
  assert.ok(!look(window).zoomed)
  step('maximise and restore')

  await ui.run(`for (let i = 0; i < 60; i++) $('tabs').append($('tabs').firstChild.cloneNode(true)); 1`)
  assert.ok(await ui.run(`$('close').getBoundingClientRect().right <= innerWidth && $('space').offsetWidth >= 48`))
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
