// Light pages turn dark, on every site but those that the user leaves out; dark ones stay as they are.
// Usage: node tests/dark.mjs [path to moray.exe]
import assert from 'node:assert/strict'
import { readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { choose, launch, serve, step, until } from './driver.mjs'

const { base, close } = await serve((request, response) => response.end(`<title>${request.url.slice(1)}</title>
  <body style="${request.url === '/night' ? 'background:#123;color:#fff' : ''}"><p>text`))
const other = base.replace('127.0.0.1', 'localhost')
const start = profile => launch(`${base}/day`, { port: 9497, ...(profile && { profile }) })
let browser = await start()
try {
  const { profile } = browser
  const page = async url => browser.connect(await until(url, async () => (await browser.targets()).find(target => target.url === url)))
  // How light the lower half is as drawn, 0 to 255: the style of the page does not change.
  const light = async tab => {
    const { data } = await tab.call('Page.captureScreenshot')
    return tab.run(`(async () => {
      const picture = await createImageBitmap(await (await fetch('data:image/png;base64,${data}')).blob())
      const pen = new OffscreenCanvas(1, 1).getContext('2d')
      pen.drawImage(picture, picture.width / 2, picture.height * 0.8, 1, 1, 0, 0, 1, 1)
      return pen.getImageData(0, 0, 1, 1).data[1]
    })()`)
  }
  const set = on => browser.ui.run(`if ($('settings').hidden) send('toggle_settings'); $('dark_pages').checked = ${on}; $('dark_pages').dispatchEvent(new Event('change', { bubbles: true })); send('toggle_settings')`)

  let day = await page(`${base}/day`)
  await until('strip', () => browser.ui.run(`!!document.querySelector('.tab')`))
  await until('drawn', async () => await light(day) > 240) // the first page takes a moment after a start
  await browser.ui.run(`send('toggle_settings')`)
  await until('settings', () => browser.ui.run(`!$('settings').hidden`))
  await set(true)
  await until('dark', async () => await light(day) < 60)
  await day.run(`location.href = '/night'`)
  const night = await page(`${base}/night`)
  await until('its own dark', async () => await light(night) === 0x22)
  step('a light page turns dark at once, a dark one keeps its colours')

  await browser.ui.run(`send('open_tab', { url: '${other}/day' })`)
  const second = await page(`${other}/day`)
  await until('another site', async () => await light(second) < 60)
  for (let tries = 1; ; tries++) {
    await browser.ui.run(`$('more').click()`)
    try { await choose(browser.pid, 5); break } catch (error) { if (tries === 3) throw error }
  }
  await until('light again', async () => await light(second) > 240)
  await second.run(`location.href = '${base}/day'`)
  day = await page(`${base}/day`)
  await until('the next site is dark', async () => await light(day) < 60)
  step('a site can be left out from the menu, and the others stay dark')

  await until('saved', () => JSON.parse(readFileSync(join(profile, 'settings.json'))).dark_pages)
  await browser.ui.run(`send('go', { text: '${other}/day' })`)
  await until('light', async () => await light(await page(`${other}/day`)) > 240)
  await browser.stop(true)
  browser = await start(profile)
  await until('strip', () => browser.ui.run(`!!document.querySelector('.tab')`))
  const again = await page(`${base}/day`)
  await until('dark after a restart', async () => await light(again) < 60)
  await set(false)
  await until('off', async () => await light(again) > 240)
  step('the choice survives a restart, and can be taken back')
} finally {
  await browser.stop()
  close()
}
