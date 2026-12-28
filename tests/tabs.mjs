// Icons, sound, dragging and pinning on the tab strip.
// Usage: node tests/tabs.mjs [path to moray.exe]
import assert from 'node:assert/strict'
import { choose, launch, serve, step, until } from './driver.mjs'

const PNG = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==', 'base64')
const { base, close } = await serve((request, response) => {
  if (request.url === '/icon.png') return response.writeHead(200, { 'content-type': 'image/png' }).end(PNG)
  if (request.url === '/favicon.ico') return response.writeHead(404).end()
  const name = request.url.slice(1)
  response.end(`<title>${name}</title>${name === 'bare' ? '' : '<link rel=icon href=/icon.png>'}<h1>${name}</h1>`)
})
let browser = await launch(`${base}/a`, { port: 9351 })
const { profile } = browser
try {
  let { ui } = browser
  const titles = () => ui.run(`[...document.querySelectorAll('.name')].map(n => n.textContent).join()`)
  const box = name => `[...document.querySelectorAll('.tab')].find(t => t.querySelector('.name').textContent === '${name}')`
  const icon = name => ui.run(`${box(name)}?.querySelector('.favicon img')?.src ?? ''`)
  const open = async name => {
    await ui.run(`$('new').click()`)
    await until('blank tab', () => ui.run(`document.querySelector('.active .name').textContent === 'Új lap'`))
    await ui.run(`address.value = '${base}/${name}'; $('bar').requestSubmit()`)
    await until(name, () => ui.run(`document.querySelector('.active .name').textContent === '${name}'`))
  }
  await until('first tab', async () => (await titles()) === 'a')
  await until('icon', async () => (await icon('a')).startsWith('data:image/png;base64,'))
  await open('b')
  await open('bare')
  await until('second icon', async () => (await icon('b')) !== '')
  assert.equal(await icon('bare'), '')
  step('tabs show the icon of their site')

  const drag = async (name, to) => {
    const at = target => ui.run(`(r => [r.left + r.width / 3, r.top + r.height / 2])(${box(target)}.getBoundingClientRect())`)
    const [[x, y], [end]] = [await at(name), await at(to)]
    const mouse = (type, x) => ui.call('Input.dispatchMouseEvent',
      { type, x, y, button: 'left', buttons: type === 'mouseReleased' ? 0 : 1, clickCount: 1 })
    await mouse('mousePressed', x)
    for (let i = 1; i <= 6; i++) await mouse('mouseMoved', x + (end - x) * i / 6 + Math.sign(end - x) * 20)
    await mouse('mouseReleased', end)
  }
  await drag('bare', 'a')
  await until('moved to the front', async () => (await titles()) === 'bare,a,b')
  assert.equal(await ui.run(`document.querySelector('.active .name').textContent`), 'bare')
  assert.equal(await ui.run(`document.querySelectorAll('.dragged, .tab[style*=translate]').length`), 0)
  await drag('bare', 'b')
  await until('moved to the end', async () => (await titles()) === 'a,b,bare')
  step('dragging changes the order')

  // Windows closes a menu when another window comes to the front, as other tests' windows do.
  const menu = async (name, nth) => {
    for (let tries = 1; ; tries++) {
      await ui.run(`${box(name)}.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true })); 1`)
      try { return await choose(browser.pid, nth) } catch (error) { if (tries === 3) throw error }
      console.log('   the menu was closed, opening it again')
    }
  }
  await menu('b', 1)
  await until('pinned', async () => (await titles()) === 'b,a,bare' && (await ui.run(`${box('b')}.classList.contains('pinned')`)))
  assert.ok(await ui.run(`${box('b')}.offsetWidth < 50`))
  await drag('bare', 'b')
  await until('stops at the pinned tab', async () => (await titles()) === 'b,bare,a')
  step('a pinned tab is small and stays in front')

  const page = await browser.connect(await until('page', async () =>
    (await browser.targets()).find(t => t.url === `${base}/bare`)))
  await page.run(`{ const audio = new AudioContext, tone = audio.createOscillator(), volume = audio.createGain()
    volume.gain.value = 0.002; tone.connect(volume).connect(audio.destination); tone.start() }`) // too quiet to hear
  const sound = () => ui.run(`${box('bare')}.querySelector('.sound')?.title`)
  await until('speaker', async () => (await sound()) === 'Némítás')
  await ui.run(`${box('bare')}.querySelector('.sound').click()`)
  await until('muted', async () => (await sound()) === 'Hang bekapcsolása')
  await menu('bare', 2)
  await until('sound again', async () => (await sound()) === 'Némítás')
  page.close()
  step('a tab that plays sound can be muted')

  await browser.stop(true)
  browser = await launch(null, { port: 9351, profile })
  ui = browser.ui
  await until('restored', async () => (await titles()) === 'b,bare,a')
  assert.ok(await ui.run(`${box('b')}.classList.contains('pinned') && ${box('b')}.classList.contains('released')`))
  await until('icon kept', async () => (await icon('b')) !== '')
  step('order, pins and icons survive a restart')

  const active = () => ui.run(`document.querySelector('.active .name').textContent`)
  await menu('bare', 3)
  await until('duplicate next to it', async () => (await titles()) === 'b,bare,bare,a')
  await ui.run(`${box('a')}.querySelector('.name').click()`)
  await until('a in front', async () => (await active()) === 'a')
  await menu('bare', 7) // of the first one
  await until('closed to the right', async () => (await titles()) === 'b,bare' && (await active()) === 'bare')
  await open('c')
  await open('d')
  await menu('c', 6)
  await until('only c and the pinned tab', async () => (await titles()) === 'b,c' && (await active()) === 'c')
  await ui.run(`$('new').dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true })); 1`)
  await until('one came back', async () => (await titles()) === 'b,c,d')
  step('duplicate, close the others, close those on the right')

  // One site has two hosts, the other one lies between them.
  const at = host => `http://${host}.localhost:${new URL(base).port}`
  for (const [host, name] of [['one', 'e'], ['two', 'f'], ['m.one', 'g'], ['two', 'h']]) {
    await ui.run(`send('open_tab', { url: '${at(host)}/${name}' })`)
    await until(name, async () => (await active()) === name)
  }
  assert.equal(await titles(), 'b,c,d,e,f,g,h')
  await menu('e', 11)
  await until('side by side', async () => (await titles()) === 'b,c,d,e,g,f,h')
  assert.equal(await active(), 'h')
  step('tabs of the same site come together')
} finally {
  await browser.stop()
  close()
}
