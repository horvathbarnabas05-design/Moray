// Background tabs must sleep, then be released, without losing the user's work.
// Usage: node tests/sleep.mjs [path to moray.exe]
import assert from 'node:assert/strict'
import { launch, serve, sleep, step, until } from './driver.mjs'

const { base, hits, close } = await serve((request, response) => {
  if (request.url === '/slow.bin') { // a download that never finishes
    response.writeHead(200, { 'content-disposition': 'attachment', 'content-length': 1e9 })
    return response.write(Buffer.alloc(100000))
  }
  response.end(`<title>${request.url.slice(1)}</title><textarea id=draft></textarea><input type=search id=search>${
    request.url === '/plain' ? '<script>setTimeout(() => document.body.insertAdjacentHTML("beforeend", "<p style=height:5000px>"), 600)</script>' : ''}`)
})
const browser = await launch(`${base}/plain`, { port: 9334, env: { MORAY_REST: '2,5' } })
const { ui, targets, connect } = browser

try {
  const page = async name => connect(await until(name, async () =>
    (await targets()).find(t => t.url === `${base}/${name}`)))
  const isLoaded = async name => (await targets()).some(t => t.url === `${base}/${name}`)
  const state = name => ui.run(`[...document.querySelectorAll('.name')].find(n => n.textContent === '${name}')?.title`)
  const show = name => ui.run(`[...document.querySelectorAll('.name')].find(n => n.textContent === '${name}').click()`)
  const open = async name => {
    await ui.run(`$('new').click()`)
    await until('blank tab', () => ui.run(`document.querySelector('.active .name').textContent === 'Új lap'`))
    await ui.run(`address.value = '${base}/${name}'; $('bar').requestSubmit()`)
    const tab = await page(name)
    await until(`${name} loaded`, () => tab.run(`document.readyState === 'complete' && !!document.querySelector('#draft')`))
    return tab
  }
  const type = async (tab, field, text) => {
    await tab.run(`document.querySelector('#${field}').focus()`)
    await tab.call('Input.insertText', { text })
  }

  const plain = await page('plain')
  await until('scrolled', () => plain.run(`scrollTo(0, 2345); scrollY === 2345`))
  plain.close()
  await until('plain title', () => state('plain')) // a page in the background may report it only later
  const draft = await open('draft')
  await type(draft, 'draft', 'unsent')
  const search = await open('search')
  await type(search, 'search', 'cats')
  const sound = await open('sound')
  await sound.run(`{ const audio = new AudioContext, tone = audio.createOscillator(), volume = audio.createGain()
    volume.gain.value = 0.002; tone.connect(volume).connect(audio.destination); tone.start() }`) // too quiet to hear
  const download = await open('download')
  // Browser.setDownloadBehavior would bypass the event under test. The unfinished
  // file goes away with the browser.
  await download.run(`location.href = '/slow.bin'; 1`)
  await until('download started', () => hits.includes('/slow.bin'))
  await open('last')
  for (const tab of [draft, search, sound, download]) tab.close() // an open debugger could keep a page awake

  await until('draft sleeps', async () => (await state('draft')) === 'draft (alszik)')
  step('a background tab sleeps')
  await until('plain released', async () => !(await isLoaded('plain')))
  await until('search released', async () => !(await isLoaded('search')))
  assert.match(await state('plain'), /újratölt/)
  step('later it is released, also after a search')

  await sleep(3000)
  assert.equal(await state('draft'), 'draft (alszik)')
  assert.ok(await isLoaded('draft'))
  assert.equal(await state('sound'), 'sound')
  assert.equal(await state('download'), 'download')
  assert.equal(await state('last'), 'last')
  step('typed text, sound, downloads and the shown tab are left alone')

  await show('draft')
  assert.equal(await (await page('draft')).run(`document.querySelector('#draft').value`), 'unsent')
  await until('draft awake', async () => (await state('draft')) === 'draft')
  step('the draft is still there after waking')

  await show('plain')
  await until('plain reloaded', async () => hits.filter(url => url === '/plain').length === 2)
  await until('address', async () => (await ui.run('address.value')) === `${base}/plain`)
  assert.equal(await state('plain'), 'plain')
  step('a released tab loads again when shown')

  const again = await page('plain')
  await until('same place', () => again.run(`scrollY === 2345`))
  await again.call('Input.dispatchMouseEvent', { type: 'mousePressed', x: 300, y: 300, button: 'left', clickCount: 1 })
  await again.run(`scrollTo(0, 100); 1`)
  await sleep(300)
  assert.equal(await again.run('scrollY'), 100)
  await again.run(`location.reload(); 1`)
  await sleep(1500)
  assert.notEqual(await again.run('scrollY'), 2345)
  step('it returns to where the user was, once, even if the page grows late')
} finally {
  await browser.stop()
  close()
}
