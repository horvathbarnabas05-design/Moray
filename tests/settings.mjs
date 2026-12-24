// Settings apply at once, to pages too, and survive a restart.
// Usage: node tests/settings.mjs [path to moray.exe] [screenshot folder]
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { launch, serve, sleep, step, until } from './driver.mjs'

const { base, close } = await serve((request, response) => response.end('<title>Page</title>'))
const start = profile => launch(`${base}/`, { port: 9347, ...(profile && { profile }) })
const page = async browser => browser.connect(await until('page', async () =>
  (await browser.targets()).find(t => t.url === `${base}/`)))
const dark = tab => tab.run(`matchMedia('(prefers-color-scheme: dark)').matches`)
const pick = (ui, id, value) =>
  ui.run(`$('${id}').value = '${value}'; $('${id}').dispatchEvent(new Event('change', { bubbles: true }))`)
const values = ui => ui.run(`['search', 'theme', 'sleep', 'block_cookies', 'tint'].map(id => $(id).value).join()`)

let browser = await start()
try {
  const { ui, profile } = browser
  let tab = await page(browser)
  await until('strip', () => ui.run(`!!document.querySelector('.tab')`))
  await ui.run(`send('toggle_settings')`)
  await until('open', () => ui.run(`!$('settings').hidden`))
  assert.equal(await values(ui), 'google,auto,5,true,true')
  await ui.run(`send('passwords', { action: 'toggle' })`)
  await until('swapped', () => ui.run(`$('settings').hidden && !$('passwords').hidden`))
  await ui.run(`send('toggle_settings')`)
  await until('swapped back', () => ui.run(`!$('settings').hidden && $('passwords').hidden`))
  step('the settings show the defaults and share the line with the passwords')

  for (const theme of ['light', 'dark']) {
    await pick(ui, 'theme', theme)
    await until(theme, async () => (await dark(tab)) === (theme === 'dark') && (await dark(ui)) === (theme === 'dark'))
  }
  step('the theme reaches the strip and the page')

  const saved = () => JSON.parse(readFileSync(join(profile, 'settings.json')))
  for (const [id, value] of [['search', 'duckduckgo'], ['sleep', '0']]) {
    await pick(ui, id, value)
    await until(id, () => String(saved()[id]) === value)
    await sleep(300) // the answer sets every choice again
  }
  await pick(ui, 'block_cookies', 'false')
  await until('saved', () => {
    const { search, theme, sleep, block_cookies } = saved()
    return search === 'duckduckgo' && theme === 'dark' && sleep === 0 && !block_cookies
  })
  if (process.argv[3]) execFileSync('powershell', ['-NoProfile', '-ExecutionPolicy', 'Bypass', '-File',
    join(process.argv[3], 'shot.ps1'), browser.pid, join(process.argv[3], 'settings.png')])
  await browser.stop(true)
  await sleep(500)
  browser = await start(profile)
  tab = await page(browser)
  assert.ok(await dark(tab))
  await until('strip', () => browser.ui.run(`!!document.querySelector('.tab')`))
  await browser.ui.run(`send('toggle_settings')`)
  await until('open', () => browser.ui.run(`!$('settings').hidden`))
  assert.equal(await values(browser.ui), 'duckduckgo,dark,0,false,true')
  step('everything is remembered after a restart')
} finally {
  await browser.stop()
  close()
}
