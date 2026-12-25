// The browser comes back by itself when a part of the engine crashes.
// Usage: node tests/crash.mjs [path to moray.exe]
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { launch, serve, sleep, step, until } from './driver.mjs'

const { base, close } = await serve((request, response) => response.end(`<title>${request.url.slice(1)}</title>x`))
const browser = await launch(`${base}/one`, { port: 9543 })
const strip = () => until('strip', async () => {
  const target = (await browser.targets()).find(t => t.title === 'Moray UI')
  const ui = target && await browser.connect(target)
  return ui && await ui.run(`!!document.querySelector('.tab')`) && ui
}, 30)
const names = ui => ui.run(`[...document.querySelectorAll('.name')].map(name => name.textContent).join()`)
const started = Date.now()
let ended = false
try {
  await browser.ui.run(`send('open_tab', { url: '${base}/two' })`)
  await until('both', async () => await names(browser.ui) === 'one,two')
  browser.ui.call('Page.crash').catch(() => {}) // never answers
  await until('the bar is back', async () => await names(await strip()) === 'one,two')
  await (await strip()).run(`send('close', { id: active })`)
  await until('it works', async () => await names(await strip()) === 'one')
  step('the bar comes back when its own process crashes')

  await (await strip()).run(`send('open_tab', { url: '${base}/three' })`)
  await until('both', async () => await names(await strip()) === 'one,three')
  await sleep(Math.max(0, 12_000 - (Date.now() - started))) // sooner it would rather give up than go round in circles
  const engine = execFileSync('powershell', ['-NoProfile', '-Command',
    `Get-CimInstance Win32_Process -Filter "ParentProcessId=${browser.pid} and Name='msedgewebview2.exe'" | % ProcessId`], { encoding: 'utf8' })
  for (const id of engine.trim().split(/\s+/)) process.kill(Number(id))
  await Promise.race([browser.exited, sleep(10_000).then(() => assert.fail('the dead window stays'))])
  const ui = await strip()
  await until('the same tabs', async () => await names(ui) === 'one,three')
  step('when the whole engine crashes, the browser starts again with its tabs')
  await ui.run(`send('quit')`).catch(() => {})
  await until('it ends', async () => { try { await browser.targets(); return false } catch { return true } })
  ended = true
} finally {
  await browser.stop()
  if (!ended) try { await (await strip()).run(`send('quit')`) } catch {}
  close()
}
