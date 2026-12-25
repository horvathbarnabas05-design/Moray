// Only the page: our bar goes, comes back with the mouse, and stays while somebody types in it.
// Usage: node tests/bare.mjs [path to moray.exe]
import assert from 'node:assert/strict'
import { launch, serve, sleep, step, until } from './driver.mjs'

const { base, close } = await serve((request, response) => response.end('<title>Page</title><p>text'))
const browser = await launch(`${base}/`, { port: 9495 })
const { ui } = browser
try {
  const page = await browser.connect(await until('page', async () =>
    (await browser.targets()).find(target => target.url === `${base}/`)))
  const sizes = async () => [await ui.run('innerHeight'), await page.run('innerHeight'), await page.run('screen.height')]
  const mouse = (x, y) => ui.call('Input.dispatchMouseEvent', { type: 'mouseMoved', x, y })
  await until('strip', () => ui.run(`!!document.querySelector('.tab')`))
  const [bar, before, screen] = await until('sizes', async () => { const all = await sizes(); return all[0] > 20 && all })
  assert.ok(before < screen)

  await ui.run(`send('toggle_bare')`)
  await until('only the page', async () => { const [ui, page] = await sizes(); return ui < 6 && page === screen })
  step('only the page shows, on the whole screen')

  await mouse(300, 1)
  await until('bar', async () => (await sizes())[0] === bar)
  assert.equal((await sizes())[1], screen, 'the page must not move')
  await ui.run('address.focus()')
  await until('typing', async () => (await sizes())[0] > bar)
  await ui.run(`leave()`)
  await sleep(300)
  assert.ok((await sizes())[0] >= bar)
  step('the bar comes with the mouse and stays while the address is used')

  await ui.run(`send('toggle_settings')`)
  await until('settings', async () => (await sizes())[0] === screen)
  await ui.run(`send('toggle_settings')`)
  await ui.run('address.blur()')
  await ui.run(`send('peek', { on: false })`)
  await until('gone again', async () => (await sizes())[0] < 6)
  step('settings open over the page, and the bar goes again')

  await page.run(`document.documentElement.requestFullscreen()`)
  await sleep(500)
  await page.run(`document.exitFullscreen()`)
  await sleep(500)
  assert.deepEqual((await sizes()).slice(1), [screen, screen])
  await ui.run(`send('toggle_bare')`)
  await until('as before', async () => { const [ui, page] = await sizes(); return ui === bar && page === before })
  step('a film in full screen changes nothing, and everything comes back')
} finally {
  await browser.stop()
  close()
}
