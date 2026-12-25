// The bar tells which tabs play, and pauses, resumes, steps and mutes them from any other tab.
// Usage: node tests/media.mjs [path to moray.exe] [folder for pictures]
import assert from 'node:assert/strict'
import { writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { launch, serve, step, until } from './driver.mjs'

// A tone of half a minute, too quiet to hear.
const rate = 8000, samples = rate * 30, wav = Buffer.alloc(44 + samples * 2)
wav.write('RIFF', 0); wav.writeUInt32LE(36 + samples * 2, 4); wav.write('WAVEfmt ', 8); wav.writeUInt32LE(16, 16)
wav.writeUInt16LE(1, 20); wav.writeUInt16LE(1, 22); wav.writeUInt32LE(rate, 24); wav.writeUInt32LE(rate * 2, 28)
wav.writeUInt16LE(2, 32); wav.writeUInt16LE(16, 34); wav.write('data', 36); wav.writeUInt32LE(samples * 2, 40)
for (let i = 0; i < samples; i++) wav.writeInt16LE(Math.round(60 * Math.sin(i / 3)), 44 + i * 2)

const audio = '<audio src="/tone.wav" loop></audio>'
const { base, close } = await serve((request, response) => {
  if (request.url === '/tone.wav') return response.setHeader('content-type', 'audio/wav'), response.end(wav)
  if (request.url === '/framed') return response.end(`<title>framed</title><iframe src="${base.replace('127.0.0.1', 'localhost')}/inner" allow="autoplay"></iframe>`)
  response.end(`<title>${request.url.slice(1)}</title>${request.url === '/quiet' ? '' : audio}${request.url === '/song' ? `<script>
    navigator.mediaSession.metadata = new MediaMetadata({ title: 'Tide', artist: 'The Eels' })
    let steps = 0
    navigator.mediaSession.setActionHandler('nexttrack', () => { steps++ })</script>` : ''}`)
})
const browser = await launch(`${base}/song`, { port: 9496 })
const { ui } = browser
try {
  const page = async name => browser.connect(await until(name, async () =>
    (await browser.targets()).find(target => target.url === `${base}/${name}`)))
  const open = async name => { await ui.run(`send('open_tab', { url: '${base}/${name}' })`); return page(name) }
  const press = (row, key) => ui.run(`$('media').children[${row}].querySelector('[data-key^="${key}"]').click()`)
  const stands = tab => tab.run(`document.querySelector('audio').paused`)

  const song = await page('song')
  await until('strip', () => ui.run(`!!document.querySelector('.tab')`))
  assert.equal(await ui.run(`$('media-button').hidden`), true)
  await until('song plays', () => song.run(`document.querySelector('audio').play().then(() => true)`))
  await until('button', () => ui.run(`!$('media-button').hidden`))
  await open('quiet')
  await ui.run(`$('media-button').click()`)
  await until('list', () => ui.run(`$('media').children.length === 2 && $('media').textContent.includes('The Eels – Tide')`))
  if (process.argv[3]) writeFileSync(join(process.argv[3], 'media.png'), Buffer.from((await ui.call('Page.captureScreenshot')).data, 'base64'))
  step('a button appears for a tab that plays, and the list names the song')

  await press(1, 'play')
  await until('paused', () => stands(song))
  await until('play offered', () => ui.run(`$('media').innerHTML.includes('#i-play')`))
  await press(1, 'play')
  await until('goes on', async () => !await stands(song))
  await press(1, 'next')
  await until('stepped', () => song.run('steps === 1'))
  assert.equal(await ui.run(`$('media').querySelector('[data-key^=previous]').disabled`), true)
  await press(1, 'mute')
  await until('muted', () => ui.run(`$('media').innerHTML.includes('#i-muted')`))
  step('pause, resume, step and mute from another tab')

  await open('framed')
  const frame = await browser.connect(await until('frame', async () =>
    (await (await fetch('http://127.0.0.1:9496/json')).json()).find(target => target.type === 'iframe')))
  await until('frame plays', () => frame.run(`document.querySelector('audio').play().then(() => true)`))
  await until('both', () => ui.run(`$('media').children.length === 3`))
  const row = await ui.run(`[...$('media').children].findIndex(row => row.textContent.includes('framed'))`)
  await press(row, 'play')
  await until('frame paused', () => stands(frame))
  await until('play offered', () => ui.run(`$('media').children[${row}].innerHTML.includes('#i-play')`))
  await press(row, 'play')
  await until('frame goes on', async () => !await stands(frame))
  step('what plays in a frame of another site obeys too')

  await press(1, 'open')
  await until('there', () => ui.run(`url === '${base}/song'`))
  await song.run(`location.href = '/quiet'`)
  await until('one left', () => ui.run(`$('media').children.length === 2`))
  step('the list leads to the tab, and forgets one that went on to another page')
} finally {
  await browser.stop()
  close()
}
