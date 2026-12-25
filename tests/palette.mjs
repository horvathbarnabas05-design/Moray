// Ctrl twice opens a search over the page, which finds tabs, pages and commands.
// Usage: node tests/palette.mjs [path to moray.exe] [folder for pictures]
import assert from 'node:assert/strict'
import { writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { launch, press, serve, sleep, step, until, windowOf } from './driver.mjs'

const CTRL = 0x11
const { base, close } = await serve((request, response) =>
  response.end(`<title>${{ '/a': 'Árvíz', '/b': 'Boat', '/c': 'Coral' }[request.url]}</title><body style="background:#cde">page`))
const browser = await launch(`${base}/a`, { port: 9499 })
const { ui } = browser
try {
  const window = windowOf(browser.pid)
  const open = () => ui.run(`!$('palette').hidden`)
  const type = async text => {
    await ui.run(`$('palette-text').value = ${JSON.stringify(text)}; findPalette()`)
    await until(text, () => ui.run(`$('palette-list').textContent.includes(${JSON.stringify(text)})`))
  }
  const rows = () => ui.run(`[...$('palette-list').children].map(row => row.querySelector('.what').textContent + ':' + row.querySelector('.kind').textContent)`)
  const key = name => ui.run(`$('palette-text').dispatchEvent(new KeyboardEvent('keydown', { key: '${name}', bubbles: true, cancelable: true }))`)
  const title = () => ui.run(`document.querySelector('.tab.active .name')?.textContent`)
  await until('a', async () => await title() === 'Árvíz')
  await ui.run(`send('open_tab', { url: '${base}/b' })`)
  await until('b', async () => await title() === 'Boat')
  await ui.run(`send('go', { text: '${base}/c' })`)
  await until('c', async () => await title() === 'Coral')

  // On a busy computer the taps can reach the browser too far apart.
  for (let tries = 0; tries < 4 && !await open(); tries++) {
    press(window, [CTRL, CTRL], CTRL)
    await sleep(400)
  }
  await until('open', open)
  await until('listed', async () => (await rows()).length > 5)
  assert.ok(await ui.run(`document.activeElement === $('palette-text')`))
  if (process.argv[3]) writeFileSync(join(process.argv[3], 'palette.png'), Buffer.from((await ui.call('Page.captureScreenshot')).data, 'base64'))
  for (let tries = 0; tries < 4 && await open(); tries++) {
    press(window, [CTRL, CTRL], CTRL)
    await sleep(400)
  }
  await until('shut', async () => !await open())
  press(window, CTRL, CTRL)
  press(window, CTRL, CTRL)
  assert.ok(!await open())
  step('two quick taps of Ctrl open and close it, slow ones do not')

  await ui.run(`send('palette', { open: true })`)
  await until('open', open)
  await type('arviz')
  assert.equal((await rows())[0], 'Árvíz:lap')
  await key('Enter')
  await until('the tab', async () => await title() === 'Árvíz' && !await open())
  step('a tab is found without its accents')

  await ui.run(`send('palette', { open: true })`)
  await until('open', open)
  await type('boat')
  assert.equal((await rows())[0], 'Boat:előzmény')
  await key('ArrowDown')
  assert.equal(await ui.run(`$('palette-list').children[1].getAttribute('aria-selected')`), 'true')
  await key('ArrowUp')
  await key('Enter')
  await until('the page', async () => await title() === 'Boat')
  step('a visited page is found, and the arrows choose')

  await ui.run(`send('palette', { open: true })`)
  await until('open', open)
  await type('beallit')
  await key('Enter')
  await until('settings', () => ui.run(`!$('settings').hidden`))
  await ui.run(`$('double_ctrl').checked = false; $('double_ctrl').dispatchEvent(new Event('change', { bubbles: true })); send('toggle_settings')`)
  await until('back', () => ui.run(`$('settings').hidden`))
  press(window, [CTRL, CTRL], CTRL)
  assert.ok(!await open())
  step('a command runs, and Ctrl can be left alone')
} finally {
  await browser.stop()
  close()
}
