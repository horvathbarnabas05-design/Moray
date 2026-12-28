// The start page: bookmarks as tiles, the parts the user wants, and a picture behind them.
// Usage: node tests/start.mjs [path to moray.exe] [screenshot folder]
import assert from 'node:assert/strict'
import { existsSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { launch, serve, sleep, step, until } from './driver.mjs'

const { base, close } = await serve((request, response) => {
  if (request.url === '/icon.svg') {
    response.setHeader('content-type', 'image/svg+xml')
    return response.end('<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32"><rect width="32" height="32" fill="#c30"/></svg>')
  }
  response.end(`<title>${request.url.slice(1)}</title>${request.url.startsWith('/saved') ? '<link rel="icon" href="/icon.svg">' : '<link rel="icon" href="data:,">'}`)
})
let browser = await launch(`${base}/saved`, { port: 9375 })
const { profile } = browser
let { ui } = browser
const title = () => ui.run(`document.querySelector('.active .name')?.textContent`)
const parts = () => ui.run(`$('start').hidden ? null : [...document.querySelectorAll('#lists h2')].map(h => h.textContent).join()`)
const pictured = () => ui.run(`$('start').classList.contains('pictured') && getComputedStyle($('start')).backgroundImage.startsWith('url("data:image/jpeg')`)
const shoot = async name => process.argv[3] &&
  writeFileSync(`${process.argv[3]}/${name}.png`, Buffer.from((await ui.call('Page.captureScreenshot')).data, 'base64'))
const ALL = 'Könyvjelzők,Legutóbbi oldalak,Adatvédelem'

try {
  await until('page', async () => (await title()) === 'saved')
  await until('icon', () => ui.run(`!!document.querySelector('.active img')?.src`))
  await ui.run(`send('toggle_bookmark')`)
  await ui.run(`address.value = '${base}/plain'; $('bar').requestSubmit()`)
  await until('second page', async () => (await title()) === 'plain')
  await until('no icon', () => ui.run(`!document.querySelector('.active img')`))
  await ui.run(`send('toggle_bookmark')`)
  await sleep(300)
  await ui.run(`$('new').click()`)
  const tiles = () => ui.run(`[...document.querySelectorAll('.favourite')].map(t => t.innerText.trim().split('\\n').join(' ') + (t.querySelector('img') ? ' +icon' : '')).sort().join('|')`)
  await until('tiles', async () => (await tiles()) === 'P plain|saved +icon')
  await until('all parts', async () => (await parts()) === ALL)
  await ui.run(`[...document.querySelectorAll('.favourite')].find(t => t.title.startsWith('saved')).click()`)
  await until('opened', async () => (await title()) === 'saved')
  step('bookmarks are tiles with the icon of the site or a letter')

  for (const name of ['closed', 'twice', 'closed', 'twice']) {
    await ui.run(`send('open_tab', { url: '${base}/${name}' })`)
    await until(name, async () => (await title()) === name)
    await ui.run(`send('close', { id: active })`)
    await until('closed', async () => (await title()) !== name)
  }
  await ui.run(`$('new').click()`)
  const closed = () => ui.run(`[...document.querySelectorAll('#lists section')].filter(s => s.firstChild.textContent === 'Nemrég bezárt lapok').map(s => [...s.querySelectorAll('.page span:first-child')].map(e => e.textContent).join()).join()`)
  await until('each once, the latest first', async () => (await closed()) === 'twice,closed')
  await shoot('start-closed')
  await ui.run(`[...document.querySelectorAll('#lists section')].find(s => s.firstChild.textContent === 'Nemrég bezárt lapok').querySelectorAll('.page')[1].click()`)
  await until('opened again', async () => (await title()) === 'closed')
  await ui.run(`$('new').click()`)
  await until('one of them is left in the list twice', async () => (await closed()) === 'twice,closed')
  step('closed tabs are listed and open again')

  const settings = async open => {
    await ui.run(`send('toggle_settings')`)
    await until('settings ' + open, () => ui.run(`$('settings').hidden === ${!open}`))
  }
  await ui.run(`$('to-customise').click()`)
  await until('its settings', () => ui.run(`!$('settings').hidden && !$('topic-start').hidden`))
  await shoot('start-settings')
  for (const name of ['closed', 'recent', 'report']) {
    await ui.run(`document.querySelector('#parts [name=${name}]').click()`)
  }
  assert.equal(await ui.run(`[...$('parts').querySelectorAll('input')].map(box => box.checked).join()`), 'true,true,true,false,false,false') // quick clicks count too
  await settings(false)
  await until('fewer parts', async () => (await parts()) === 'Könyvjelzők')
  step('parts can be switched off')

  // A picture larger than any screen; what is kept has to be small.
  const photo = join(profile, 'photo.png')
  writeFileSync(photo, Buffer.from(await ui.run(`(() => {
    const c = Object.assign(document.createElement('canvas'), { width: 3000, height: 1500 }), pen = c.getContext('2d')
    const fill = pen.createLinearGradient(0, 0, 3000, 1500); fill.addColorStop(0, '#f6d365'); fill.addColorStop(1, '#4b2c82')
    pen.fillStyle = fill; pen.fillRect(0, 0, 3000, 1500); return c.toDataURL().split(',')[1] })()`), 'base64'))
  const choose = async path => {
    const { root } = await ui.call('DOM.getDocument')
    const { nodeId } = await ui.call('DOM.querySelector', { nodeId: root.nodeId, selector: '#picture' })
    await ui.call('DOM.setFileInputFiles', { nodeId, files: [path] })
  }
  const kept = join(profile, 'background.jpg')
  await choose(join(profile, 'settings.json'))
  await until('refused', () => ui.run(`/nem kép/.test($('choose-picture').textContent)`))
  assert.ok(!existsSync(kept))
  await choose(photo)
  await until('shown', pictured)
  const size = await ui.run(`(async () => { const i = new Image; i.src = $('start').style.backgroundImage.slice(5, -2); await i.decode(); return i.width + 'x' + i.height })()`)
  assert.equal(size, '1920x960')
  await shoot('start-picture')
  step('a chosen picture is kept small, and what is no picture is refused')

  // Another setting must not undo the start page.
  await settings(true)
  await ui.run(`$('sleep').value = '0'; $('sleep').dispatchEvent(new Event('change', { bubbles: true }))`)
  await until('saved', () => JSON.parse(readFileSync(join(profile, 'settings.json'))).sleep === 0)
  await browser.stop(true)
  browser = await launch(null, { port: 9375, profile })
  ui = browser.ui
  await until('strip', () => ui.run(`!!document.querySelector('.tab')`))
  await ui.run(`$('new').click()`)
  await until('kept', async () => (await parts()) === 'Könyvjelzők' && (await pictured()))
  await until('icons kept', async () => (await tiles()) === 'P plain|saved +icon')
  step('it is the same after a restart')

  // Bookmark each page in the moment its address shows, when the tab still has the icon of the last one.
  await ui.run(`{ const old = window.render; let last = ''; window.render = state => { old(state); if (state.url !== last && /quick/.test(last = state.url)) send('toggle_bookmark') } } 1`)
  for (let nth = 0; nth < 10; nth++) for (const name of ['saved' + nth, 'quick' + nth]) {
    await ui.run(`address.value = '${base}/${name}'; $('bar').requestSubmit()`)
    await until(name, async () => (await title()) === name && await ui.run(`!!document.querySelector('.active img')`) === name.startsWith('saved'))
  }
  await ui.run(`$('new').click()`)
  await until('ten more', async () => (await tiles()).split('|').filter(tile => tile.includes('quick')).length >= 8)
  assert.doesNotMatch(await tiles(), /quick\d \+icon/)
  step('a bookmark never gets the icon of the page before')

  await ui.run(`send('private_window')`)
  const secret = await until('private window', async () => {
    for (const target of (await browser.targets()).filter(t => t.title === 'Moray UI')) {
      const strip = await browser.connect(target)
      if (await strip.run(`document.documentElement.classList.contains('private') && !!document.querySelector('.tab')`)) return strip
      strip.close()
    }
  })
  await sleep(500)
  assert.equal(await secret.run(`$('start').classList.contains('pictured') || !$('to-customise').hidden || !!document.querySelector('.favourite')`), false)
  await secret.run(`send('close_window')`).catch(() => {})
  await ui.run(`$('no-picture').click()`)
  await until('gone', async () => !(await pictured()) && !existsSync(kept))
  step('a private window keeps its own look, and the picture can be removed')
} finally {
  await browser.stop()
  close()
}
