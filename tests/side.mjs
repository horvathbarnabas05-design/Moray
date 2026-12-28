// The tabs in a column on the left: icons only, or with their titles.
// Usage: node tests/side.mjs [path to moray.exe] [command that takes a picture of the window]
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { launch, serve, sleep, step, until } from './driver.mjs'

const { base, close } = await serve((request, response) => response.end(`<title>${request.url.slice(1)}</title><h1>${request.url}</h1>`))
let browser = await launch(`${base}/one`, { port: 9546 })
let { ui } = browser
const { profile } = browser
const page = async name => browser.connect(await until(name, async () => (await browser.targets()).find(t => t.url === `${base}/${name}`)))
const names = (strip = ui) => strip.run(`[...document.querySelectorAll('.name')].map(name => name.textContent).join()`)
const middle = (name, strip = ui) => strip.run(`(r => [r.left + r.width / 2, r.top + r.height / 2])([...document.querySelectorAll('.tab')].find(tab => tab.textContent.includes('${name}')).getBoundingClientRect())`)
const mouse = (type, x, y) => ui.call('Input.dispatchMouseEvent', { type, x, y, button: 'left', buttons: type === 'mouseReleased' ? 0 : 1, clickCount: 1 })
const shot = async name => { if (process.argv[3]) { await sleep(400); execFileSync('powershell', ['-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', process.argv[3], browser.pid, name], { stdio: 'inherit' }) } }
const open = async name => {
  await ui.run(`send('open_tab', { url: '${base}/${name}' })`)
  await until(name, () => ui.run(`document.querySelector('.active .name').textContent === '${name}'`))
}
const near = (a, b) => Math.abs(a - b) <= 1.5

try {
  const one = await page('one')
  await until('strip', () => ui.run(`!!document.querySelector('.tab')`))
  const [width, height] = await one.run('[innerWidth, innerHeight]')
  await ui.run(`send('toggle_settings')`)
  await until('settings', () => ui.run(`!$('settings').hidden`))
  await ui.run(`$('layout').querySelector('[value=vertical]').click()`)
  await until('column', () => ui.run(`$('side').contains($('tabs')) && $('settings').getBoundingClientRect().left === 52`))
  await shot('side-settings')
  await ui.run(`send('toggle_settings')`)
  await until('beside the page', async () => { const [w, h] = await one.run('[innerWidth, innerHeight]'); return near(width - w, 52) && near(h - height, 38) })
  assert.ok(await ui.run(`(b => near => Math.abs(b.width - b.height) < 1)(document.querySelector('.tab').getBoundingClientRect())()`))
  step('the page gets the height of the row and gives a narrow column')

  for (const name of ['two', 'three']) await open(name)
  await ui.run(`document.elementFromPoint(...${JSON.stringify(await middle('one'))}).click()`)
  await until('first', () => ui.run(`document.querySelector('.active .name').textContent === 'one'`))
  await shot('side-narrow')
  await ui.run(`$('widen').click()`)
  await until('wide', async () => near(width - await one.run('innerWidth'), 220))
  assert.ok(await ui.run(`getComputedStyle(document.querySelector('.name')).color !== 'rgba(0, 0, 0, 0)' && document.querySelector('.name').offsetWidth > 100`))
  await shot('side-wide')
  step('its button shows the titles')

  const [x, y] = await middle('one'), [, end] = await middle('three')
  await mouse('mousePressed', x, y)
  for (let i = 1; i <= 6; i++) await mouse('mouseMoved', x, y + (end - y) * i / 6 + 8)
  await mouse('mouseReleased', x, end)
  await until('moved down', async () => await names() === 'two,three,one')
  assert.equal(await ui.run(`document.querySelectorAll('.dragged, .tab[style*=translate]').length`), 0)
  step('dragging changes the order')

  const strips = async () => {
    const found = []
    for (const target of (await browser.targets()).filter(t => t.title === 'Moray UI')) found.push(await browser.connect(target))
    return found
  }
  const [fromX, fromY] = await middle('two')
  await mouse('mousePressed', fromX, fromY)
  for (let i = 1; i <= 8; i++) await mouse('mouseMoved', fromX + i * 60, fromY + 200)
  await until('own window', async () => (await strips()).length === 2)
  const [backX, backY] = await middle('three')
  await mouse('mouseMoved', backX, backY + 40)
  await until('mark', () => ui.run(`!$('mark').hidden && $('mark').offsetWidth > 100 && $('mark').offsetHeight === 3`))
  await mouse('mouseReleased', backX, backY + 40)
  await until('back between them', async () => (await strips()).length === 1 && ['three,two,one', 'three,one,two'].includes(await names()))
  step('a tab can be pulled out of the column and put back')

  await ui.call('Emulation.setFocusEmulationEnabled', { enabled: true })
  await ui.run(`address.focus(); address.value = 'one'; address.dispatchEvent(new Event('input', { bubbles: true }))`)
  await until('suggestions', () => ui.run(`!$('found').hidden && $('found').getBoundingClientRect().left === 220`))
  await shot('side-found')
  await ui.run(`address.blur()`)
  await until('gone', () => ui.run(`$('found').hidden`))
  await ui.run(`send('palette', { open: true })`)
  await until('quick search', () => ui.run(`!$('palette').hidden`))
  await shot('side-palette')
  await ui.run(`send('palette', { open: false })`)
  await until('closed', () => ui.run(`$('palette').hidden`))
  await ui.run(`send('toggle_memory')`)
  await until('memory', () => ui.run(`!$('memory').hidden && $('memory').getBoundingClientRect().left === 220`))
  await shot('side-memory')
  await ui.run(`send('toggle_memory')`)
  step('lists stand beside the column')

  const active = await page(await ui.run(`document.querySelector('.active .name').textContent`))
  const screen = await active.run('[screen.width, screen.height]')
  const fills = async () => String(await active.run('[innerWidth, innerHeight]')) === String(screen)
  await ui.run(`send('toggle_bare')`)
  await until('only the page', async () => await fills() && await ui.run('innerHeight < 6'))
  await ui.run(`send('peek', { on: true })`)
  await until('column over the page', async () => await fills() && await ui.run(`innerHeight === screen.height && $('side').offsetWidth === 220`))
  await ui.run(`send('peek', { on: false })`)
  await until('gone', () => ui.run('innerHeight < 6'))
  await ui.run(`send('toggle_bare')`)
  await until('as before', async () => near(width - await active.run('innerWidth'), 220))
  await active.run(`document.documentElement.requestFullscreen()`)
  await until('film', fills)
  await active.run(`document.exitFullscreen()`)
  await until('after the film', async () => near(width - await active.run('innerWidth'), 220))
  step('without the bar and in full screen the page fills the screen')

  await ui.run(`$('new').click()`)
  await until('start page', () => ui.run(`!$('start').hidden && $('start').getBoundingClientRect().left === 220`))
  await shot('side-start')
  await browser.stop(true)
  await sleep(500)
  browser = await launch(null, { port: 9546, profile })
  ui = browser.ui
  await until('remembered', () => ui.run(`$('side').contains($('tabs')) && $('side').offsetWidth === 220 && !!document.querySelector('.tab')`))
  await ui.run(`send('toggle_settings')`)
  await until('settings', () => ui.run(`!$('settings').hidden`))
  await ui.run(`$('tint').click()`)
  await sleep(300)
  assert.equal(await ui.run(`$('side').offsetWidth`), 220)
  await ui.run(`$('layout').querySelector('[value=separate]').click()`)
  await until('two rows', () => ui.run(`$('strip').contains($('tabs')) && $('settings').getBoundingClientRect().left === 0`))
  step('it survives a restart, and the way back is open')
} finally {
  await browser.stop()
  close()
}
