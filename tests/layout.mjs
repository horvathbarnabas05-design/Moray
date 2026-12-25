// The tabs in a row of their own, or beside the address, which then lies on the open tab.
// Usage: node tests/layout.mjs [path to moray.exe] [screenshot folder]
import assert from 'node:assert/strict'
import { writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { launch, serve, sleep, step, until } from './driver.mjs'

const { base, close } = await serve((request, response) => response.end(`<title>${request.url.slice(1)}</title>`))
let browser = await launch(`${base}/one`, { port: 9397 })
let { ui } = browser
const { profile } = browser
const page = async name => browser.connect(await until(name, async () => (await browser.targets()).find(t => t.url === `${base}/${name}`)))
const count = () => ui.run(`document.querySelectorAll('.tab').length`)
const pick = async layout => {
  await ui.run(`$('layout').querySelector('[value=${layout}]').click()`)
  await until(layout, () => ui.run(`document.documentElement.classList.contains('compact') === ${layout === 'compact'}`))
}
// Everything of the bar in its place: the address on the open tab, and all of that between the buttons.
const placed = () => ui.run(`(() => {
  const box = e => e.getBoundingClientRect(), open = box(document.querySelector('.tab.active')), field = box($('field'))
  const tabs = box($('tabs')), last = $('shield')
  return field.width > 60 && Math.abs(field.left - open.left - 30) < .5 && open.right - field.right > 27.5 && field.top === open.top && field.bottom === open.bottom
    && open.left >= tabs.left - 1 && open.right <= tabs.right + 1 && box($('forward')).right <= tabs.left && tabs.right + 23.5 <= box(last).left
    && box($('more')).right <= box($('minimise')).left && box($('close')).right <= innerWidth
    && $('field').contains(document.elementFromPoint((field.left + field.right) / 2, field.top + 16))
    && box($('place')).width >= (!$('insecure').hidden && innerWidth > 700 ? 110 : 40) })()`)
const inPlace = what => until(what, placed)
const shot = async name => process.argv[3] &&
  writeFileSync(join(process.argv[3], name + '.png'), Buffer.from((await ui.call('Page.captureScreenshot')).data, 'base64'))

try {
  const one = await page('one')
  await until('strip', () => ui.run(`!!document.querySelector('.tab')`))
  const all = await one.run('innerHeight') // under the two rows
  await ui.run(`send('toggle_settings')`)
  await until('settings', () => ui.run(`!$('settings').hidden`))
  await until('room for the pictures', () => ui.run(`$('layout').querySelector('[value=separate]').checked && $('settings').getBoundingClientRect().bottom <= innerHeight`))
  await pick('compact')
  await shot('layout-settings')
  await ui.run(`send('toggle_settings')`)
  const scale = await ui.run('devicePixelRatio')
  await until('more of the page', async () => Math.abs(await one.run('innerHeight') - all - 38) <= 1 / scale + 1)
  await until('one row', () => ui.run('Math.abs(innerHeight - 46) <= 1'))
  await inPlace('one tab')
  assert.equal(await ui.run(`document.querySelector('.active').offsetWidth`), 560)
  step('one row leaves 38 more pixels to the page')

  await ui.call('Emulation.setFocusEmulationEnabled', { enabled: true })
  await until('site', async () => (await ui.run(`$('site').textContent`)) === new URL(base).host)
  await ui.run(`$('new').click()`)
  await until('second tab', async () => await count() === 2)
  await inPlace('new tab')
  await ui.run(`address.focus(); address.value = 'half typed'; address.dispatchEvent(new Event('input'))`)
  assert.deepEqual(await ui.run(`[document.querySelector('.tab.active'), $('field')].map(e => getComputedStyle(e).outlineStyle)`), ['solid', 'none'], 'the ring goes around the whole tab')
  await one.run(`document.title = 'changed behind'`)
  await until('drawn anew', () => ui.run(`document.querySelector('.name').textContent === 'changed behind'`))
  assert.ok(await ui.run(`address.value === 'half typed' && document.activeElement === address`))
  step('an address stays while the tabs are drawn anew')

  await ui.run(`address.value = '${base}/two'; $('bar').requestSubmit()`)
  await until('two', () => ui.run(`document.querySelector('.active .name').textContent === 'two'`))
  await inPlace('page')
  await ui.run(`document.querySelector('.name').click()`)
  await until('first tab', () => ui.run(`document.querySelector('.tab').classList.contains('active')`))
  await inPlace('other tab')
  await sleep(700)
  assert.deepEqual([await ui.run('url'), (await browser.targets()).filter(t => t.url === base + '/two').length], [base + '/one', 1], 'a click on a tab opens nothing in it')
  const names = () => ui.run(`[...document.querySelectorAll('.name')].map(name => name.textContent).join()`)
  assert.equal(await names(), 'changed behind,two')
  const mouse = (type, x) => ui.call('Input.dispatchMouseEvent', { type, x, y: 23, button: 'left', buttons: type === 'mouseReleased' ? 0 : 1, clickCount: 1 })
  const from = await ui.run(`document.querySelector('.active').getBoundingClientRect().left + 16`)
  await mouse('mousePressed', from)
  for (let i = 1; i <= 8; i++) await mouse('mouseMoved', from + i * 60) // at once over the address
  assert.equal(await ui.run(`getComputedStyle($('field')).visibility`), 'hidden')
  await mouse('mouseReleased', from + 480)
  await until('dragged', async () => await names() === 'two,changed behind')
  await inPlace('after dragging')
  assert.equal(await ui.run('url'), base + '/one')
  step('the open tab can be dragged by its icon')

  const port = new URL(base).port, long = 'www-my-bank-hu-'.repeat(4) + 'x'
  for (const host of ['bank.hu.evil.localhost', 'xn--bnk-6cd.localhost', `${long}.${long}.evil.localhost`]) {
    await ui.run(`address.value = 'http://${host}:${port}/'; $('bar').requestSubmit(); address.blur()`)
    await until(host, () => ui.run(`getComputedStyle($('site')).display !== 'none' && $('site').textContent === '${host}:${port}'`))
  }
  assert.ok(await ui.run(`(([name, box]) => name.left < box.left && name.right <= box.right)([$('site').firstChild, $('site')].map(e => e.getBoundingClientRect()))`), 'the end of a long name shows')
  step('the real name of the site shows on the tab')

  for (let n = 3; n <= 40; n++) await ui.run(`send('new_tab')`)
  await until('many tabs', async () => await count() === 40, 30)
  await inPlace('last of many')
  await shot('layout-many')
  await ui.run(`document.querySelector('.name').click()`)
  await until('first of many', () => ui.run(`document.querySelector('.tab').classList.contains('active')`))
  await inPlace('first of many')
  for (const width of [480, 561, 701, 1000]) {
    await ui.call('Emulation.setDeviceMetricsOverride', { width, height: 46, deviceScaleFactor: 1, mobile: false })
    await inPlace(`${width} wide`)
  }
  await ui.call('Emulation.clearDeviceMetricsOverride')
  await ui.run(`document.querySelector('.active .close').click()`)
  await until('closed', async () => await count() === 39)
  await inPlace('after closing')
  step('the address lies on the open tab, among many tabs and in a narrow window')

  await browser.stop(true)
  await sleep(500)
  browser = await launch(null, { port: 9397, profile })
  ui = browser.ui
  await until('remembered', () => ui.run(`document.documentElement.classList.contains('compact') && !!document.querySelector('.tab.active')`))
  await inPlace('after a restart')
  await ui.run(`send('toggle_settings')`)
  await until('settings', () => ui.run(`!$('settings').hidden && $('layout').querySelector('[value=compact]').checked`))
  await pick('separate')
  await ui.run(`send('toggle_settings')`)
  await until('two rows', () => ui.run(`(([field, tabs]) => field.bottom <= tabs.top && $('strip').contains($('tabs')))([$('field'), $('tabs')].map(e => e.getBoundingClientRect()))`))
  step('the choice survives a restart, and the way back is open')
} finally {
  await browser.stop()
  close()
}
