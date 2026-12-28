// Settings apply at once, to pages too, and survive a restart.
// Usage: node tests/settings.mjs [path to moray.exe] [screenshot folder]
import assert from 'node:assert/strict'
import { readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { launch, serve, sleep, step, until } from './driver.mjs'

const { base, close } = await serve((request, response) => response.end('<title>Page</title>'))
const start = profile => launch(`${base}/`, { port: 9347, ...(profile && { profile }) })
const page = async browser => browser.connect(await until('page', async () =>
  (await browser.targets()).find(t => t.url === `${base}/`)))
const dark = tab => tab.run(`matchMedia('(prefers-color-scheme: dark)').matches`)
const pick = (ui, id, value) =>
  ui.run(`setChoice('${id}', ${JSON.stringify(value)}); $('${id}').dispatchEvent(new Event('change', { bubbles: true }))`)
const values = ui => ui.run(`['search', 'theme', 'sleep', 'block_cookies', 'tint'].map(choice).join()`)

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
  step('the settings show the defaults and give way to the passwords')

  assert.equal(await ui.run(`$('site').textContent`), 'Beállítások')
  await until('the whole window', () => ui.run(`Math.abs($('settings').getBoundingClientRect().bottom - innerHeight) <= 1 && innerHeight > 400`))
  for (const nth of await ui.run('topics.map((_, nth) => nth)')) {
    await ui.run(`$('topics').children[${nth}].click()`)
    assert.equal(await ui.run(`topics.filter(topic => !topic.hidden).map(topic => topic.querySelector('h2').textContent).join() === $('topics').children[${nth}].textContent`), true)
    if (process.argv[3]) writeFileSync(join(process.argv[3], `settings-${nth}.png`), Buffer.from((await ui.call('Page.captureScreenshot')).data, 'base64'))
  }
  assert.match(await ui.run(`$('folder-path').textContent`), /^[A-Z]:\\/)
  assert.equal(await ui.run(`$('version').textContent`), '0.3.7')
  step('every topic opens, and the page fills the window')

  const report = () => ui.run(`$('report').value`)
  assert.match(await report(), /^Mi történt\?[^]*\nMoray \d+\.\d+\.\d+, WebView2 \d+[\d.]+, Windows 1[01] \(\d{5}\)$/)
  assert.doesNotMatch(await report(), /http|127\.0|\\|@/)
  await ui.run(`$('report').value = 'Kifagyott. ' + $('report').value; $('report').dispatchEvent(new Event('change', { bubbles: true }))`)
  await ui.run(`send('toggle_settings')`)
  await until('closed', () => ui.run(`$('settings').hidden`))
  await ui.run(`send('toggle_settings')`)
  await until('opened', () => ui.run(`!$('settings').hidden`))
  assert.match(await report(), /^Kifagyott\. Mi történt/)
  // The clipboard is the user's own, so only see that the copy would work and what it would take.
  assert.equal(await ui.run(`{ document.execCommand = what => { window.copied = document.queryCommandEnabled(what) && String(getSelection()); return true }
    $('copy-report').click(); window.copied === $('report').value && $('report-note').textContent.startsWith('A vágólapra') }`), true)
  await ui.run(`openTopic('topic-look')`)
  step('a report names the versions and nothing else, and what was written stays')

  const open = () => ui.run(`!$('settings').hidden`)
  await ui.run(`document.querySelector('.tab.active').click()`)
  await until('the tab brings the page back', async () => !await open())
  await ui.run(`send('toggle_settings')`)
  await until('open again', open)
  await ui.run(`send('go', { text: '${base}/' })`)
  await until('an address brings the page back', async () => !await open())
  await ui.run(`send('toggle_settings')`)
  await until('open again', open)
  assert.ok(await ui.run(`$('topics').contains(document.activeElement)`))
  for (const type of ['keyDown', 'keyUp']) await ui.call('Input.dispatchKeyEvent', { type, key: 'Escape', code: 'Escape', windowsVirtualKeyCode: 27 })
  await until('Escape closes it', async () => !await open())
  await ui.run(`send('toggle_settings')`)
  await until('open again', open)
  step('a tab, an address or Escape leads back to the page')

  for (const theme of ['light', 'dark']) {
    await pick(ui, 'theme', theme)
    await until(theme, async () => (await dark(tab)) === (theme === 'dark') && (await dark(ui)) === (theme === 'dark'))
  }
  step('the theme reaches the strip and the page')

  const saved = () => JSON.parse(readFileSync(join(profile, 'settings.json')))
  for (const [id, value] of [['search', 'duckduckgo'], ['sleep', '0']]) {
    await pick(ui, id, value)
    await until(id, () => String(saved()[id]) === value)
  }
  await pick(ui, 'block_cookies', false)
  await until('saved', () => {
    const { search, theme, sleep, block_cookies } = saved()
    return search === 'duckduckgo' && theme === 'dark' && sleep === 0 && !block_cookies
  })
  // The menu and the quick search send this one, so the switch in the settings has to follow.
  for (const on of [true, false, true]) {
    await ui.run(`send('toggle_saver')`)
    await until('saver ' + on, async () => saved().saver === on && (await ui.run(`choice('saver')`)) === on)
  }
  await pick(ui, 'tint', false)
  await until('the others leave it alone', () => saved().tint === false && saved().saver === true)
  await pick(ui, 'tint', true)
  await until('tint', () => saved().tint === true)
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
