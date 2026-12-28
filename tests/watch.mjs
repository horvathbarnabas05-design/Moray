// A page, or a part of it, that Moray looks at every day, and tells when it changed.
// Usage: node tests/watch.mjs [path to moray.exe] [screenshot folder]
import assert from 'node:assert/strict'
import { writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { DatabaseSync } from 'node:sqlite'
import { launch, serve, sleep, step, until } from './driver.mjs'

let price = '100 Ft', status = 200, looks = 0
const { base, close } = await serve((request, response) => {
  if (request.url === '/shop') looks++
  response.statusCode = request.url === '/shop' ? status : 200
  response.end(`<!doctype html><title>${request.url.slice(1)}</title><link rel="icon" href="data:,"><style>body{margin:0} div{height:100px;width:300px}</style>
    <div id="price"></div><div id="news">${looks}</div><script>
    setTimeout(() => { price.textContent = '${price}' }, 300)
    if (document.hidden) { open('/popup'); alert('stop'); navigator.geolocation.getCurrentPosition(() => {}) }</script>`)
})
const browser = await launch(`${base}/shop`, { port: 9548, env: { MORAY_REST: '4,900' } })
const { ui, profile } = browser
const shoot = async name => process.argv[3] &&
  writeFileSync(join(process.argv[3], name + '.png'), Buffer.from((await ui.call('Page.captureScreenshot')).data, 'base64'))
// As if a day had passed.
const tomorrow = () => { const db = new DatabaseSync(join(profile, 'pages.db')); db.exec('PRAGMA busy_timeout = 3000; UPDATE watch SET due = 0'); db.close() }
const saved = () => { const db = new DatabaseSync(join(profile, 'pages.db'), { readOnly: true }); try { return db.prepare('SELECT part, text, old, lost FROM watch ORDER BY id').all().map(row => ({ ...row })) } finally { db.close() } }
const pages = async () => (await browser.targets()).filter(t => t.type === 'page' && t.url.startsWith(base)).length

try {
  const shop = await browser.connect(await until('page', async () => (await browser.targets()).find(t => t.url === `${base}/shop`)))
  await until('price', () => shop.run(`document.querySelector('#price')?.textContent === '100 Ft'`))
  await ui.run(`send('toggle_watch')`)
  await until('picking', async () => /^Kattints/.test(await ui.run(`$('watch-hint').textContent`)) && shop.run(`!!window.__morayPick`))
  await shop.call('Input.dispatchKeyEvent', { type: 'keyDown', key: 'Escape', code: 'Escape', windowsVirtualKeyCode: 27 })
  await until('cancelled', () => ui.run(`$('watch').hidden`))
  assert.deepEqual(saved(), [])
  await ui.run(`send('toggle_watch')`)
  await until('picking again', () => shop.run(`!!window.__morayPick`))
  await shoot('watch-pick')
  for (const type of ['mouseMoved', 'mousePressed', 'mouseReleased'])
    await shop.call('Input.dispatchMouseEvent', { type, x: 50, y: 50, button: 'left', clickCount: 1 })
  await until('watching', async () => /^Figyelem/.test(await ui.run(`$('watch-hint').textContent`)))
  await until('first look', () => saved()[0]?.text === '100 Ft', 20)
  assert.deepEqual(saved(), [{ part: '#price', text: '100 Ft', old: null, lost: 0 }])
  await until('its page is gone', async () => await pages() === 1)
  assert.equal(await ui.run(`document.querySelectorAll('.tab').length`), 1, 'it opens nothing')
  await ui.run(`send('toggle_watch')`)
  step('a click chooses what to watch, and Moray looks at it unseen')

  const before = looks
  tomorrow()
  await until('looked', () => looks > before, 20)
  await until('done', async () => await pages() === 1, 20)
  assert.ok(await ui.run(`$('changed').hidden`), 'the rest of the page may change')
  status = 500
  tomorrow()
  await until('an error', () => saved()[0].lost === 1, 20)
  assert.ok(await ui.run(`$('changed').hidden`))
  step('the same price and a broken site are no change')

  status = 200
  price = '<b>90 Ft</b>'
  tomorrow()
  await until('told', () => ui.run(`!$('changed').hidden`), 20)
  assert.equal(await ui.run(`$('changed').firstElementChild.textContent`), 'Megváltozott: shop – „100 Ft” → „<b>90 Ft</b>”')
  await shoot('watch-changed')
  await ui.run(`$('new').click()`)
  const row = () => ui.run(`[...document.querySelectorAll('#lists section')].find(s => s.firstChild.textContent === 'Figyelt oldalak')?.querySelector('.page').innerText`)
  await until('on the start page', async () => /100 Ft.*90 Ft/.test(await row()))
  await shoot('watch-start')
  await ui.run(`$('changed-calm').click()`)
  await until('known', () => ui.run(`$('changed').hidden`))
  await until('calm', async () => !/100 Ft/.test(await row()))
  step('a new price is told once, and stands on the start page')

  await ui.run(`document.querySelector('#lists .later .remove').click()`)
  await until('no more', async () => saved().length === 0 && !(await row()))
  await ui.run(`send('open_tab', { url: '${base}/other' })`)
  await until('other', () => ui.run(`document.querySelector('.active .name').textContent === 'other'`))
  await ui.run(`send('toggle_watch')`)
  await until('button', () => ui.run(`!$('watch-page').hidden`))
  await ui.run(`$('watch-page').click()`)
  await until('whole page', () => /100 Ft|90 Ft/.test(saved()[0]?.text ?? ''), 20)
  assert.equal(saved()[0].part, '')
  step('it can be stopped, and a whole page can be watched too')
} finally {
  await browser.stop()
  close()
}
