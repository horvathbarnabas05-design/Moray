// Pulling down with the touchpad at the top of a page loads it again.
// Usage: node tests/pull.mjs [path to moray.exe] [screenshot folder]
import assert from 'node:assert/strict'
import { writeFileSync } from 'node:fs'
import { launch, serve, sleep, step, until } from './driver.mjs'

let loads = 0
const { base, close } = await serve((request, response) => {
  if (request.url === '/' || request.url === '/map') loads++
  response.setHeader('content-security-policy', "default-src 'self' 'unsafe-inline'; require-trusted-types-for 'script'")
  response.end(`<!doctype html><title>Page</title><link rel="icon" href="data:,"><style>body{height:4000px${request.url === '/map' ? ';overscroll-behavior:none' : ''}}
    #box{height:200px;overflow:auto}</style><div id="box"><p style="height:900px">inner</p></div><textarea></textarea>`)
})
const browser = await launch(`${base}/`, { port: 9547 })
const { ui } = browser
try {
  const page = await browser.connect(await until('page', async () => (await browser.targets()).find(t => t.url === `${base}/`)))
  await until('loaded', () => page.run(`document.readyState === 'complete' && !!document.querySelector('textarea')`))
  const wheel = async (deltaY, times, y = 400) => {
    for (let i = 0; i < times; i++) await page.call('Input.dispatchMouseEvent', { type: 'mouseWheel', x: 600, y, deltaX: 0, deltaY })
  }
  await page.run(`addEventListener('wheel', event => { window.pulls = (window.pulls ?? 0) + 1 }, { passive: true })`)
  const stays = async what => { const before = loads; await what(); await sleep(500); assert.equal(loads, before) }
  await stays(() => wheel(-15, 12))
  assert.ok(await page.run('window.pulls > 5'), 'the page sees the touchpad')
  assert.equal(await page.run('document.documentElement.lastElementChild.tagName'), 'BODY', 'the circle goes')
  await stays(() => wheel(-120, 8))
  step('a short pull and the wheel of a mouse do nothing')

  await page.run('scrollTo(0, 300)')
  await sleep(300)
  await stays(() => wheel(-15, 50))
  await page.run('scrollTo(0, 0); box.scrollTop = 200')
  await sleep(300)
  await stays(() => wheel(-15, 50, 100))
  await stays(async () => { await wheel(-15, 28); await wheel(15, 28) })
  step('scrolling to the top does not count, nor taking the pull back')

  await page.run('scrollTo(0, 0)')
  await sleep(400)
  await wheel(-15, 28)
  if (process.argv[3]) writeFileSync(`${process.argv[3]}/pull.png`, Buffer.from((await page.call('Page.captureScreenshot')).data, 'base64'))
  await until('loaded again', () => loads === 2)
  step('a long pull from the top loads the page again')

  await until('loaded', () => page.run(`document.readyState === 'complete' && !!document.querySelector('textarea')`))
  await page.run(`document.querySelector('textarea').focus()`)
  await page.call('Input.insertText', { text: 'a draft' })
  await stays(() => wheel(-15, 50))
  await page.call('Page.navigate', { url: `${base}/map` })
  await until('map', () => page.run(`location.pathname === '/map' && document.readyState === 'complete'`))
  await sleep(300)
  await stays(() => wheel(-15, 50))
  step('a typed text stays, and so does a page that wants no pull')

  await ui.run(`send('toggle_settings')`)
  await until('settings', () => ui.run(`!$('settings').hidden`))
  await ui.run(`$('pull_refresh').click()`)
  await sleep(300)
  await ui.run(`send('toggle_settings')`)
  await ui.run(`send('open_tab', { url: '${base}/?off' })`)
  const off = await browser.connect(await until('new tab', async () => (await browser.targets()).find(t => t.url === `${base}/?off`)))
  await until('loaded', () => off.run(`document.readyState === 'complete' && !!document.querySelector('textarea')`))
  await off.run('window.same = true')
  for (let i = 0; i < 50; i++) await off.call('Input.dispatchMouseEvent', { type: 'mouseWheel', x: 600, y: 400, deltaX: 0, deltaY: -15 })
  await sleep(500)
  assert.equal(await off.run('window.same'), true)
  step('it can be switched off')
} finally {
  await browser.stop()
  close()
}
