// A video in its small window, and a picture of a whole page.
// Usage: node tests/capture.mjs [path to hellbender.exe]
import assert from 'node:assert/strict'
import { mkdtempSync, readFileSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { answer, choose, giveFile, launch, serve, sleep, step, until } from './driver.mjs'

const VIDEO = `<title>video</title><div id=host></div><script>
  const root = host.attachShadow({ mode: 'open' }) // as many players do
  root.innerHTML = '<video muted width=320 height=180 disablepictureinpicture></video>'
  const video = root.firstChild, canvas = document.createElement('canvas')
  const pen = canvas.getContext('2d')
  setInterval(() => { pen.fillStyle = 'hsl(' + Date.now() / 10 % 360 + ' 90% 50%)'; pen.fillRect(0, 0, 320, 180) }, 50)
  video.srcObject = canvas.captureStream(20); video.play()</script>`
const LONG = `<title>long: "page"?</title><body style="margin:0;background:#fff"><div style="height:6000px"></div>
  <img src="/last.svg" loading="lazy" style="display:block;width:100%;height:100px">`
const { base, close } = await serve((request, response) => {
  if (request.url === '/last.svg') {
    response.setHeader('content-type', 'image/svg+xml')
    return response.end('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 9 1" preserveAspectRatio="none"><rect width="9" height="1" fill="#00c800"/></svg>')
  }
  const endless = '<title>endless</title><body style="margin:0"><div style="height:40000px;background:#c80000"></div>'
  response.end({ '/video': VIDEO, '/long': LONG, '/endless': endless }[request.url] ?? '<title>plain</title>')
})
const profile = mkdtempSync(join(tmpdir(), 'hellbender-test-'))
writeFileSync(join(profile, 'sites.json'), '{"zoom":{"127.0.0.1":1.5}}') // the engine counts differently on zoomed pages
const browser = await launch(`${base}/video`, { port: 9368, profile, env: { HELLBENDER_REST: '1,2' } })
const { ui, pid } = browser
const menu = async nth => {
  for (let tries = 1; ; tries++) { // another window can close the menu
    await ui.run(`$('more').click()`)
    try { return await choose(pid, nth) } catch (error) { if (tries === 3) throw error }
  }
}
const title = () => ui.run(`document.querySelector('.tab.active .name')?.textContent`)
const go = async name => {
  await ui.run(`address.value = '${base}/${name}'; $('bar').requestSubmit()`)
  await until(name, async () => (await title()).startsWith(name))
}
const rest = () => ui.run(`document.querySelector('.name').title`)

try {
  const page = await browser.connect(await until('video', async () => (await browser.targets()).find(t => t.url === `${base}/video`)))
  const small = () => page.run('!!document.pictureInPictureElement')
  await until('playing', () => page.run('video.currentTime > 0'))
  await menu(6)
  await until('small window', small)
  await ui.run(`$('new').click()`)
  await sleep(4000) // twice the time after which other tabs are released
  assert.equal(await rest(), 'video')
  const before = await page.run('video.currentTime')
  await until('still playing', async () => await page.run('video.currentTime') > before)
  step('a silent video goes on in its small window while its tab is hidden')

  await ui.run(`document.querySelector('.name').click()`)
  await until('back', async () => (await title()) === 'video')
  await menu(6)
  await until('big again', async () => !(await small()))
  page.close()
  await ui.run(`$('new').click()`)
  await until('now it sleeps', async () => /alszik/.test(await rest()))
  await go('plain')
  await menu(6)
  assert.match(await answer(pid), /nem találtam olyan videót/)
  step('it comes back, and a page without a video says so')

  const file = join(profile, 'page.png')
  // Size of the picture, and the colours in the middle of its first and last line.
  const look = () => ui.run(`(async () => {
    const image = Object.assign(new Image, { src: 'data:image/png;base64,${readFileSync(file).toString('base64')}' })
    await image.decode()
    const { width, height } = image
    const canvas = Object.assign(document.createElement('canvas'), { width: 1, height: 2 }), pen = canvas.getContext('2d')
    for (const [to, from] of [0, height - 2].entries()) pen.drawImage(image, width / 2, from, 1, 1, 0, to, 1, 1)
    return { width, height, top: [...pen.getImageData(0, 0, 1, 1).data].slice(0, 3), bottom: [...pen.getImageData(0, 1, 1, 1).data].slice(0, 3) } })()`)
  const picture = async () => {
    writeFileSync(file, '')
    // A file that exists would bring up a question, so give a new name each time.
    const fresh = file.replace('page', 'page' + Date.now())
    await menu(7)
    await giveFile(pid, fresh)
    await until('file', () => { const png = readFileSync(fresh); writeFileSync(file, png); return png.length })
    return look()
  }
  await go('long')
  const long = await picture()
  const ratio = await ui.run('devicePixelRatio')
  assert.equal(long.height, Math.round(6100 * 1.5 * ratio))
  assert.deepEqual([long.top, long.bottom], [[255, 255, 255], [0, 200, 0]])
  step('the picture shows the page to its end, with what loads late')

  await go('endless')
  const saved = picture()
  const notice = answer(pid)
  const endless = await saved
  assert.match(await notice, /alja lemaradt/)
  assert.ok(endless.height > 16000 && endless.height <= 16384)
  assert.deepEqual(endless.bottom, [200, 0, 0])
  step('a page that is too long says that its end is missing')
} finally {
  await browser.stop()
  close()
}
