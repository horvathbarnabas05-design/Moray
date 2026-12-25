// Shift and a click float a page over the one shown; it can be closed, or kept as a tab.
// Usage: node tests/quick.mjs [path to moray.exe]
import assert from 'node:assert/strict'
import { launch, press, serve, sleep, step, until, windowOf } from './driver.mjs'

const [ENTER, SHIFT, ESCAPE] = [0x0D, 0x10, 0x1B]
const { base, close } = await serve((request, response) =>
  response.end(`<title>${request.url.slice(1)}</title><a id="link" href="/second">link</a><input id="text">`))
const browser = await launch(`${base}/first`, { port: 9500 })
const { ui } = browser
try {
  const window = windowOf(browser.pid)
  const find = async path => (await browser.targets()).find(target => target.url === base + path)
  const page = async path => browser.connect(await until(path, () => find(path)))
  const names = () => ui.run(`[...document.querySelectorAll('.tab .name')].map(name => name.textContent).join('|')`)
  const floats = () => ui.run(`!$('quick').hidden && $('quick').querySelector('.what').textContent`)
  await until('strip', async () => await names() === 'first')
  const first = await page('/first')
  // Enter on a link is a click for the engine, and takes the same way with Shift.
  const open = async () => {
    await first.run(`document.getElementById('link').focus()`)
    press(window, ENTER, SHIFT)
    await until('floating', async () => await floats() === 'second')
    return page('/second')
  }
  await ui.run(`send('activate', { id: Number(document.querySelector('.tab').dataset.id) })`)

  let second = await open()
  assert.equal(await names(), 'first', 'it is no tab yet')
  const width = await first.run(`innerWidth`)
  await until('its size', async () => await second.run(`innerWidth`) < width * 0.95 && await second.run(`innerWidth`) > width * 0.6)
  assert.equal(await first.run(`document.visibilityState`), 'visible')
  assert.equal(await second.run(`document.visibilityState`), 'visible')
  step('Shift and a click float the page over the other')

  press(window, ESCAPE)
  await until('closed', async () => await floats() === false && !await find('/second'))
  assert.equal(await names(), 'first')
  step('Escape closes it')

  second = await open()
  await second.run(`document.getElementById('text').value = 'typed'`)
  await ui.run(`$('quick-keep').click()`)
  await until('a tab', async () => await names() === 'first|second' && await floats() === false)
  assert.equal(await second.run(`document.getElementById('text').value`), 'typed', 'not loaded again')
  await until('whole size', async () => await second.run(`innerWidth`) === width)
  step('kept as a tab, it goes on where it was')

  await ui.run(`send('activate', { id: Number(document.querySelector('.tab').dataset.id) })`)
  await until('first', () => first.run(`document.visibilityState === 'visible'`))
  await open()
  await ui.run(`send('new_tab')`)
  await until('gone', async () => await floats() === false)
  await sleep(300)
  assert.equal((await names()).split('|').length, 3)
  step('it goes with the page below it')
} finally {
  await browser.stop()
  close()
}
