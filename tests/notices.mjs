// The windows that ask about cookies are hidden, the page scrolls, and a switch in the settings brings them back.
// Usage: node tests/notices.mjs [path to moray.exe]
import { writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { launch, serve, step, until } from './driver.mjs'

const { base, close } = await serve((request, response) => response.end(`<title>Page</title>
  <style>body { overflow: hidden }</style><p id=text>text</p><div class=consent>Accept our cookies?</div>`))
const browser = await launch(`${base}/`, { port: 9482 })
const { ui, targets, connect, stop, profile } = browser
const pick = value => ui.run(`setChoice('hide_notices', ${value}); $('hide_notices').dispatchEvent(new Event('change', { bubbles: true }))`)
try {
  const tab = await connect(await until('page', async () => (await targets()).find(t => t.url === `${base}/`)))
  const loaded = () => until('loaded', () => tab.run(`document.readyState === 'complete' && !!document.querySelector('#text')`))
  await loaded() // a reload before that would stop the first load
  // Whether the question shows, and whether the page scrolls. The new lists take a moment, so load it until it is so.
  const see = async (what, wanted) => until(what, async () => {
    await tab.run(`location.reload()`).catch(() => {})
    await new Promise(done => setTimeout(done, 300))
    await loaded()
    return await tab.run(`[document.querySelector('.consent').getClientRects().length > 0, getComputedStyle(document.body).overflow, document.querySelector('#text').getClientRects().length].join()`) === wanted
  })
  await see('asked', 'true,hidden,1')
  await ui.run(`send('toggle_settings')`)
  await until('settings', () => ui.run(`!$('settings').hidden && $('hide_notices').checked`))
  writeFileSync(join(profile, 'filters', 'cookies.txt'), '[Adblock Plus 2.0]\n##.consent\n127.0.0.1##body:style(overflow: auto !important)\n')
  await pick(false)
  await see('still asked', 'true,hidden,1')
  await pick(true)
  await see('hidden', 'false,auto,1')
  step('the question is hidden, and the page can be scrolled again')
  await pick(false)
  await see('asked again', 'true,hidden,1')
  step('the switch works at once, without a restart')
} finally {
  await stop()
  close()
}
