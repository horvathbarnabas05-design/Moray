// A tab dragged out of the strip goes on in a window of its own, and joins another one on its strip.
// Usage: node tests/windows.mjs [path to moray.exe] [screenshot folder]
import assert from 'node:assert/strict'
import { writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { choose, launch, moveWindow, serve, sleep, step, until, windowOf } from './driver.mjs'

const { base, hits, close } = await serve((request, response) => response.end(
  `<title>${request.url.slice(1)}</title><input id="i"><a id="a" target="_blank" href="/linked">x</a>`))
let browser = await launch(`${base}/one`, { port: 9463 })
const { ui, profile } = browser

const known = new Map()
// The strips of all windows, in the order in which they were first seen.
const strips = async () => {
  const open = (await browser.targets()).filter(t => t.title === 'Moray UI')
  for (const target of open) if (!known.has(target.id)) known.set(target.id, await browser.connect(target))
  for (const id of known.keys()) if (!open.some(t => t.id === id)) known.delete(id)
  return [...known.values()]
}
const names = strip => strip.run(`[...document.querySelectorAll('.name')].map(name => name.textContent).join()`)
const all = async () => Promise.all((await strips()).map(names))
const shows = (...want) => until(want.join(' | '), async () => {
  const got = await all()
  if (got.join('|') === want.join('|')) return true
  throw new Error(got.join(' | '))
})
const page = async name => browser.connect(await until(name, async () => (await browser.targets()).find(t => t.url === `${base}/${name}`)))
const mouse = (strip, type, x, y) => strip.call('Input.dispatchMouseEvent',
  { type, x, y, button: 'left', buttons: type === 'mouseReleased' ? 0 : 1, clickCount: 1 })
const middle = (strip, name) => strip.run(`(() => { const box = [...document.querySelectorAll('.tab')].find(tab => tab.querySelector('.name').textContent === '${name}').getBoundingClientRect(); return [box.left + 60, box.top + box.height / 2] })()`)
const place = strip => strip.run('[screenX, screenY]')
const shot = async (strip, name) => process.argv[3] &&
  writeFileSync(join(process.argv[3], name + '.png'), Buffer.from((await strip.call('Page.captureScreenshot')).data, 'base64'))
const pull = async (strip, name, dx, dy) => {
  const [x, y] = await middle(strip, name)
  await mouse(strip, 'mousePressed', x, y)
  await mouse(strip, 'mouseMoved', x + 2, y + 12)
  await mouse(strip, 'mouseMoved', x + dx, y + dy)
  return [x + dx, y + dy]
}

try {
  for (const name of ['two', 'three']) {
    await ui.run(`$('new').click()`)
    await until('start page', () => ui.run(`!$('start').hidden`))
    await ui.run(`address.value = '${base}/${name}'; $('bar').requestSubmit()`)
    await until(name, () => ui.run(`document.querySelector('.active .name').textContent === '${name}'`))
  }
  await shows('one,two,three')
  const two = await page('two')
  await two.run(`document.getElementById('i').value = 'half typed'; window.kept = 1`)

  const [x, y] = await pull(ui, 'two', 100, 300)
  await shows('one,three', 'two')
  const second = (await strips())[1]
  const from = await until('the window is in its place', () => place(second))
  await mouse(ui, 'mouseMoved', x + 80, y + 50)
  await until('the window follows', async () => {
    const [left, top] = await place(second)
    return Math.abs(left - from[0] - 80) <= 2 && Math.abs(top - from[1] - 50) <= 2
  })
  await mouse(ui, 'mouseReleased', x + 80, y + 50)
  assert.deepEqual(await two.run(`[document.getElementById('i').value, window.kept, document.visibilityState]`), ['half typed', 1, 'visible'])
  assert.equal(hits.filter(url => url === '/two').length, 1, 'the page was not loaded again')
  await until('its address', async () => await second.run('url') === base + '/two')
  await until('its size', async () => await two.run('innerHeight') > 400)
  step('a tab pulled out goes on in a window of its own')

  await two.run(`document.title = 'renamed'`)
  await shows('one,three', 'renamed')
  await two.call('Runtime.evaluate', { expression: `document.getElementById('a').click()`, userGesture: true })
  await shows('one,three', 'renamed,linked')
  await two.run(`document.title = 'two'`)
  await second.run(`send('toggle_bookmark')`)
  await until('bookmark', () => second.run(`$('star').getAttribute('aria-pressed') === 'true'`))
  step('what a page says and opens belongs to its new window')

  await second.run(`send('toggle_settings')`)
  await until('settings', () => second.run(`!$('settings').hidden`))
  for (const layout of ['compact', 'separate']) {
    await second.run(`$('layout').querySelector('[value=${layout}]').click()`)
    await until(layout + ' everywhere', async () => (await Promise.all((await strips()).map(strip => strip.run(`document.documentElement.classList.contains('compact')`)))).every(is => is === (layout === 'compact')))
  }
  await second.run(`send('toggle_settings')`)
  step('both windows have the same settings')

  // Close the linked tab, then the window has one tab and goes with it.
  await second.run(`[...document.querySelectorAll('.tab')].find(tab => tab.textContent.includes('linked')).querySelector('.close').click()`)
  await shows('one,three', 'two')
  const [mainX, mainY] = await place(ui), [secondX, secondY] = await place(second)
  const [threeX, stripY] = await middle(ui, 'three')
  const [gripX, gripY] = await middle(second, 'two')
  await mouse(second, 'mousePressed', gripX, gripY)
  await mouse(second, 'mouseMoved', gripX + 10, gripY)
  // This view moves along, so tell it where the mouse is as seen from there.
  const over = async () => { const [left, top] = await place(second); return [mainX + threeX - 30 - left, mainY + stripY - top] }
  await until('mark on the other strip', async () => { await mouse(second, 'mouseMoved', ...await over()); await sleep(100); return ui.run(`!$('mark').hidden`) })
  await shot(ui, 'windows-mark')
  await mouse(second, 'mouseMoved', (await over())[0], (await over())[1] + 400)
  await until('no mark', () => ui.run(`$('mark').hidden`))
  await until('mark again', async () => { await mouse(second, 'mouseMoved', ...await over()); await sleep(100); return ui.run(`!$('mark').hidden`) })
  await mouse(second, 'mouseReleased', ...await over())
  await shows('one,two,three')
  await until('no mark', () => ui.run(`$('mark').hidden`))
  assert.deepEqual(await two.run(`[document.getElementById('i').value, window.kept, document.visibilityState]`), ['half typed', 1, 'visible'])
  assert.equal(await ui.run(`document.querySelector('.active .name').textContent`), 'two')
  step('dropped on another strip, it joins that window at that place')

  const [backX, backY] = await pull(ui, 'three', 50, 200)
  await shows('one,two', 'three')
  const again = await middle(ui, 'one')
  await mouse(ui, 'mouseMoved', again[0] - 40, again[1])
  await until('mark on its own strip', () => ui.run(`!$('mark').hidden`))
  await mouse(ui, 'mouseReleased', again[0] - 40, again[1])
  await shows('three,one,two')
  step('it can go back in the same movement')

  const menu = async (strip, name, nth) => {
    const chosen = choose(browser.pid, nth)
    await strip.run(`send('tab_menu', { id: Number([...document.querySelectorAll('.tab')].find(tab => tab.textContent.includes('${name}')).dataset.id) })`)
    await chosen
  }
  await menu(ui, 'one', 9)
  await shows('three,two', 'one')
  await menu((await strips())[1], 'one', 10)
  await shows('three,two,one')
  await menu(ui, 'one', 9)
  await shows('three,two', 'one')
  step('the menu of a tab does the same without a mouse')

  // Of each window: its tabs, the active one, and where it is.
  const state = async () => (await Promise.all((await strips()).map(strip => strip.run(
    `[[...document.querySelectorAll('.name')].map(name => name.textContent).join(), document.querySelector('.active .name').textContent, screenX, screenY, innerWidth, innerHeight, document.documentElement.classList.contains('maximised')]`)))).toSorted()
  const start = async port => {
    known.clear()
    browser = await launch(null, { port, profile })
  }
  const same = async want => until('the same windows', async () => {
    const got = await state()
    if (JSON.stringify(got) === JSON.stringify(want)) return true
    throw new Error(JSON.stringify(got) + ' instead of ' + JSON.stringify(want))
  })
  moveWindow(windowOf(browser.pid), 60, 50, 900, 600)
  await until('narrower', async () => (await state()).some(window => window[4] < 950))
  await ui.run(`$('new').click()`)
  await until('start page', () => ui.run(`!$('start').hidden`))
  await ui.run(`address.value = '${base}/four'; $('bar').requestSubmit()`)
  await shows('three,two,four', 'one')
  // A move is only saved with the next change, or within a minute.
  for (const strip of await strips()) for (let i = 0; i < 2; i++) await strip.run(`send('toggle_settings')`)
  await until('settings closed again', async () => (await state()).every(window => window[5] < 100))
  await sleep(500)
  let before = await state()
  await browser.stop(true) // as if it crashed
  await start(9464)
  await same(before)
  step('after a crash every window comes back with its tabs, in its place')

  const wide = (await strips())[0]
  await wide.run(`send('toggle_maximised')`)
  await until('maximised', async () => (await state()).some(window => window[6]))
  before = await state()
  await wide.run(`send('quit')`).catch(() => {})
  await until('it ends', () => Promise.race([browser.exited.then(() => true), sleep(100)]))
  await sleep(1000)
  await start(9465)
  await same(before)
  for (const strip of await strips()) if (await strip.run(`document.documentElement.classList.contains('maximised')`)) await strip.run(`send('toggle_maximised')`)
  await until('its size from before', async () => (await state()).every(window => !window[6]) && (await state()).filter(window => window[4] < 950).length === 1)
  step('the exit command keeps them all, and a maximised one knows its size')

  const four = await until('four', async () => { for (const strip of await strips()) if ((await names(strip)).includes('four')) return strip })
  await four.run(`[...document.querySelectorAll('.tab')].find(tab => tab.textContent.includes('four')).querySelector('.close').click()`)
  await until('closed', async () => (await all()).toSorted().join('|') === 'one|three,two')
  known.clear()
  for (const target of (await browser.targets()).filter(t => t.title === 'Moray UI')) { const strip = await browser.connect(target); if ((await names(strip)).includes('three')) known.set(target.id, strip) }
  await shows('three,two', 'one')
  await (await strips())[1].run(`send('close_window')`).catch(() => {})
  await shows('three,two')
  await (await strips())[0].run(`send('reopen_tab')`)
  await until('one is back', async () => (await all())[0].split(',').includes('one'))
  step('closing one window leaves the other, and its tab can be opened again')
} finally {
  await browser.stop()
  close()
}
