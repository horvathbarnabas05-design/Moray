// The shown tab must sleep in a minimised window, and go on where it was afterwards.
// Usage: node tests/minimise.mjs [path to hellbender.exe]
import assert from 'node:assert/strict'
import { launch, serve, showWindow, sleep, step, until, windowOf } from './driver.mjs'

const { base, hits, close } = await serve((request, response) => response.end(`<title>page</title>
  <script>const me = Math.random(); setInterval(() => fetch('/tick?' + me), 200)</script>`))
const browser = await launch(`${base}/page`, { port: 9340, env: { HELLBENDER_REST: '2,4' } })
const { ui, targets, connect, pid } = browser
const ticks = () => hits.filter(url => url.startsWith('/tick'))
const ticksDuring = async ms => { const before = ticks().length; await sleep(ms); return ticks().length - before }

try {
  await until('page runs', () => ticks().length > 3)
  const window = windowOf(pid)
  showWindow(window, 6)
  await sleep(6000)
  assert.equal(await ticksDuring(2500), 0)
  step('the shown page sleeps in a minimised window')

  showWindow(window, 9)
  assert.ok(await ticksDuring(2500) > 4)
  assert.equal(new Set(ticks()).size, 1) // the same page, not a reloaded one
  assert.equal(hits.filter(url => url === '/page').length, 1)
  assert.equal(await ui.run(`document.querySelector('.active .name').title`), 'page')
  step('it goes on without loading again')

  const page = await connect((await targets()).find(t => t.url === `${base}/page`))
  await page.run(`{ const audio = new AudioContext, tone = audio.createOscillator(), volume = audio.createGain()
    volume.gain.value = 0.002; tone.connect(volume).connect(audio.destination); tone.start() }`) // too quiet to hear
  page.close()
  await sleep(1000)
  showWindow(window, 6)
  await sleep(5000)
  assert.ok(await ticksDuring(2500) > 0)
  step('music goes on in a minimised window')
} finally {
  await browser.stop()
  close()
}
