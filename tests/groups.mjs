// Named groups of tabs: the strip shows one of them, and no tab gets lost.
// Usage: node tests/groups.mjs [path to hellbender.exe]
import assert from 'node:assert/strict'
import { choose, launch, serve, step, until } from './driver.mjs'

const { base, close } = await serve((request, response) => response.end(`<title>${request.url.slice(1)}</title>`))
let browser = await launch(`${base}/a`, { port: 9366 })
const { profile } = browser
let { ui } = browser
const strip = () => ui.run(`[$('group').hidden ? '' : $('group').textContent, ...[...document.querySelectorAll('.tab .name')].map(n => n.textContent)].join()`)
const tiles = () => ui.run(`$('overview').hidden ? null : [...document.querySelectorAll('.tile .caption')].map(c => c.textContent).join()`)
const chips = () => ui.run(`[...document.querySelectorAll('#groups [aria-pressed]')].map(c => c.textContent).join()`)
const shows = wanted => until(wanted, async () => (await strip()) === wanted)
const click = (selector, text) => ui.run(`[...document.querySelectorAll('${selector}')].find(e => e.textContent.startsWith('${text}')).click()`)
const go = name => ui.run(`address.value = '${base}/${name}'; $('bar').requestSubmit()`)
const name = text => ui.run(`$('group-name').value = '${text}'; $('naming').requestSubmit()`)
const menu = async (tab, nth) => {
  for (let tries = 1; ; tries++) { // another window can close the menu
    await ui.run(`[...document.querySelectorAll('.tab')].find(t => t.textContent === '${tab}').dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true })); 1`)
    try { return await choose(browser.pid, nth) } catch (error) { if (tries === 3) throw error }
  }
}

try {
  await shows(',a')
  for (const tab of ['b', 'c']) {
    await ui.run(`$('new').click()`)
    await until('new tab', async () => (await strip()).endsWith('Új lap'))
    await go(tab)
    await until(tab, async () => (await strip()).endsWith(tab))
  }
  await menu('b', 8) // to a new group
  await until('asks for a name', () => ui.run(`!$('overview').hidden && !$('naming').hidden && document.activeElement === $('group-name')`))
  await name('  Suli  &  <b>munka  ')
  await shows('Suli & <b>munka,b')
  assert.equal(await tiles(), null)
  step('a tab moves to a new group, and the strip shows only that')

  await ui.run(`$('group').click()`)
  await until('its tiles', async () => (await tiles()) === 'b' && (await chips()) === 'Lapok2,Suli & <b>munka1')
  await click('#groups button', 'Lapok')
  await until('the others', async () => (await tiles()) === 'a,c')
  await ui.run(`$('lookup').value = '${base.slice(-5)}'; $('lookup').dispatchEvent(new Event('input')); 1`)
  await until('search looks everywhere', async () => (await tiles()) === 'a,b,c')
  await click('.tile .show', 'c')
  await shows(',a,c')
  step('the overview shows one group, a search all of them, a click goes there')

  await menu('a', 9) // to the existing group
  await shows(',c')
  await ui.run(`$('all-tabs').click()`)
  await until('open', async () => (await tiles()) === 'c')
  await click('#groups button', '+ Új')
  await name('Zene')
  await shows('Zene,Új lap')
  await go('d')
  await shows('Zene,d')
  await browser.stop(true)
  browser = await launch(null, { port: 9366, profile })
  ui = browser.ui
  await shows('Zene,d')
  step('a group can start empty, and groups survive a restart')

  await ui.run(`$('all-tabs').click()`)
  await until('counts', async () => (await chips()) === 'Lapok1,Suli & <b>munka2,Zene1')
  await click('#groups button', 'Átnevezés')
  await name('Hobbi')
  await shows('Hobbi,d')
  await click('#groups button', 'Suli')
  await until('viewed', async () => (await tiles()) === 'a,b')
  await click('#groups button', 'Feloszlatás')
  await until('back among the usual ones', async () => (await chips()) === 'Lapok3,Hobbi1' && (await tiles()).split(',').sort().join() === 'a,b,c')
  await click('#groups button', 'Hobbi')
  await until('d', async () => (await tiles()) === 'd')
  await ui.run(`document.querySelector('.tile .remove').click()`)
  await until('the empty group is gone', async () => (await chips()) === 'Lapok3')
  step('rename, break up, close: only the closed tab goes')
} finally {
  await browser.stop()
  close()
}
