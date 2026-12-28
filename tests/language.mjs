// The interface speaks Hungarian and English: it follows Windows or the choice, changes at once and stays so.
// Usage: node tests/language.mjs [path to moray.exe] [screenshot folder]
import assert from 'node:assert/strict'
import { readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { answer, launch, serve, sleep, step, until } from './driver.mjs'

const { base, close } = await serve((request, response) => response.end('<title>Page</title>'))
const start = (language, profile) =>
  launch(`${base}/`, { port: 9481, env: { MORAY_LANGUAGE: language }, ...(profile && { profile }) })
const pick = (ui, value) =>
  ui.run(`setChoice('language', '${value}'); $('language').dispatchEvent(new Event('change', { bubbles: true }))`).catch(() => {})
const lang = async (ui, wanted) => until(wanted, () => ui.run(`document.documentElement.lang === '${wanted}' && !!document.querySelector('.tab')`))
const shoot = async (ui, name) => process.argv[3] &&
  writeFileSync(join(process.argv[3], name + '.png'), Buffer.from((await ui.call('Page.captureScreenshot')).data, 'base64'))
// Every text and label of the interface, hidden ones too, that has a Hungarian letter or stands in the dictionary.
const hungarian = ui => ui.run(`(() => {
  const found = [], texts = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT)
  while (texts.nextNode()) if (!texts.currentNode.parentElement.closest('script, style, #folder-path')) found.push(texts.currentNode.data)
  for (const box of document.querySelectorAll('*')) for (const name of ['title', 'aria-label', 'placeholder']) found.push(box.getAttribute(name) ?? '')
  return found.filter(text => /[áéíóöőúüű]/i.test(text) || (english[text.trim()] ?? text.trim()) !== text.trim())
})()`)

let browser = await start('de')
try {
  let { ui, profile, pid } = browser
  await lang(ui, 'en')
  assert.equal(await ui.run(`$('back').ariaLabel`), 'Back')
  assert.deepEqual(await hungarian(ui), [])
  step('it is English on a Windows that is not Hungarian')

  await ui.run(`send('toggle_settings')`)
  await until('settings', () => ui.run(`!$('settings').hidden`))
  assert.equal(await ui.run(`$('site').textContent`), 'Settings')
  assert.equal(await ui.run(`[...$('topics').children].map(topic => topic.textContent).join()`),
    'Appearance,Start page,Search,Privacy,Downloads,Performance,Shortcuts,Extensions,Passwords,Backup,About')
  await shoot(ui, 'english-settings')
  await ui.run(`openTopic('topic-passwords'); askLogins()`)
  await until('count', () => ui.run(`$('saved-count').textContent === 'None yet.'`))
  await ui.run(`send('toggle_settings')`)
  for (const [command, box] of [['toggle_downloads', 'files'], ['toggle_shield', 'stopped'], ['toggle_hiding', 'hiding'], ['toggle_overview', 'overview']]) {
    await ui.run(`send('${command}')`)
    await until(command, () => ui.run(`!$('${box}').hidden && ($('${box}').children.length > 0)`))
    assert.deepEqual(await hungarian(ui), [], command)
    await ui.run(`send('${command}')`)
    await until(command + ' closed', () => ui.run(`$('${box}').hidden`))
  }
  await ui.run(`send('toggle_memory')`)
  await until('memory', () => ui.run(`/in total/.test($('memory').textContent)`))
  assert.deepEqual(await hungarian(ui), [])
  await ui.run(`send('toggle_memory'); send('new_tab')`)
  await until('start page', () => ui.run(`!$('start').hidden && /Reading|Bookmarks/.test($('lists').textContent)`))
  assert.deepEqual(await hungarian(ui), [])
  await shoot(ui, 'english-start')
  step('no part of the interface is left in Hungarian')

  const question = answer(pid)
  await sleep(500)
  await ui.run(`send('clear_history')`)
  assert.match(await question, /^Delete all history\?/)
  step('the messages are English too')

  await ui.run(`send('toggle_settings')`)
  await until('settings', () => ui.run(`!$('settings').hidden`))
  await pick(ui, 'hungarian')
  await lang(ui, 'hu')
  await until('the settings stay open', () => ui.run(`!$('settings').hidden && $('site').textContent === 'Beállítások' && $('language').value === 'hungarian'`))
  assert.equal(await ui.run(`$('tabs').children.length`), 2)
  assert.ok((await hungarian(ui)).length > 50)
  await shoot(ui, 'hungarian-settings')
  step('another choice applies at once, in place')

  await until('saved', () => JSON.parse(readFileSync(join(profile, 'settings.json'))).language === 'hungarian')
  await browser.stop(true)
  await sleep(500)
  browser = await start('de', profile)
  await lang(browser.ui, 'hu')
  step('the choice outlives a restart, whatever Windows speaks')

  await browser.ui.run(`send('settings', { language: 'english' })`).catch(() => {})
  await lang(browser.ui, 'en')
  await browser.ui.run(`send('settings', { language: 'auto' })`)
  await sleep(1000)
  assert.equal(await browser.ui.run(`document.documentElement.lang`), 'en')
  step('the language of Windows can be had back')
} finally {
  await browser.stop()
  close()
}
