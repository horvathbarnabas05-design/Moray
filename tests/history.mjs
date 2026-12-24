// History, bookmarks, and tabs that come back after the browser is killed.
// Usage: node tests/history.mjs [path to hellbender.exe]
import assert from 'node:assert/strict'
import { launch, serve, sleep, step, until } from './driver.mjs'

const TITLES = { '/rust': 'Rust nyelv', '/zold': 'ZÖLD Tükörfúrógép', '/evil': '&lt;img src=x onerror="window.hacked=1">' }
const { base, hits, close } = await serve((request, response) =>
  response.end(`<title>${TITLES[request.url] ?? 'Page ' + request.url}</title><h1>${request.url}</h1>`))
const helpers = ({ ui }) => {
  const found = () => ui.run(`[...document.querySelectorAll('#found [role=option]')].map(row => row.dataset.url)`)
  return {
    found,
    titles: () => ui.run(`[...document.querySelectorAll('.name')].map(n => n.textContent)`),
    current: () => ui.run(`document.querySelector('.active .name')?.textContent`),
    type: text => ui.run(`address.value = ${JSON.stringify(text)}; address.dispatchEvent(new Event('input')); 1`),
    press: key => ui.run(`address.dispatchEvent(new KeyboardEvent('keydown', { key: '${key}', cancelable: true })); 1`),
    go: text => ui.run(`address.value = ${JSON.stringify(text)}; $('bar').requestSubmit()`),
    finds: (what, paths) => until(what, async () => (await found()).join() === paths.map(p => base + p).join()),
  }
}

let browser = await launch(`${base}/rust`, { port: 9336 })
const { profile } = browser
let second
try {
  let { ui } = browser
  let { found, titles, current, type, press, go, finds } = helpers(browser)
  const loaded = title => until(title, async () => (await current()) === title)
  const height = () => ui.run('innerHeight')
  await loaded('Rust nyelv')
  await go(`${base}/zold`)
  await loaded('ZÖLD Tükörfúrógép')
  await go(`${base}/evil`)
  await until('evil title', async () => (await current()).startsWith('<img'))

  const closed = await height()
  await type('tükör zöld')
  await finds('search by title', ['/zold'])
  await until('room for the list', async () => (await height()) > closed)
  await type('')
  await finds('latest first', ['/evil', '/zold', '/rust'])
  assert.equal(await ui.run('window.hacked'), undefined)
  await press('Escape')
  await until('list closed', async () => (await height()) === closed && (await ui.run(`$('found').hidden`)))
  step('typing finds visited pages, Escape closes the list')

  await type('rust')
  await finds('rust', ['/rust'])
  await press('ArrowDown')
  await ui.run(`$('bar').requestSubmit()`)
  await loaded('Rust nyelv')
  await until('list closed', async () => (await height()) === closed)
  step('arrow and Enter open a result')

  await ui.run(`$('star').click()`)
  await until('star on', () => ui.run(`$('star').getAttribute('aria-pressed') === 'true'`))
  await go(`${base}/zold`)
  await loaded('ZÖLD Tükörfúrógép')
  await until('star off', () => ui.run(`$('star').getAttribute('aria-pressed') === 'false'`))
  await type('')
  await finds('bookmark first', ['/rust', '/zold', '/evil'])
  await ui.run(`document.querySelectorAll('.remove')[2].click()`)
  await finds('removed', ['/rust', '/zold'])
  await press('Escape')
  step('bookmarks lead the list and pages can be removed')

  await ui.run(`$('new').click()`)
  await until('blank', async () => (await current()) === 'Új lap')
  await go(`${base}/third`)
  await loaded('Page /third')
  await ui.run(`document.querySelector('.name').click()`)
  await loaded('ZÖLD Tükörfúrógép')

  const reopen = () => ui.run(`$('new').dispatchEvent(new MouseEvent('contextmenu', { cancelable: true })); 1`)
  const closeActive = () => ui.run(`document.querySelector('.active .close').click()`)
  for (const path of ['/a', '/b']) {
    await ui.run(`$('new').click()`)
    await until('blank', async () => (await current()) === 'Új lap')
    await go(base + path)
    await loaded('Page ' + path)
  }
  for (let left = 3; left > 1; left--) {
    await closeActive()
    await until('closed', async () => (await titles()).length === left)
    if (left > 2) await ui.run(`[...document.querySelectorAll('.name')].find(n => n.textContent === 'Page /a').click()`)
    if (left > 2) await loaded('Page /a')
  }
  await reopen()
  await loaded('Page /a')
  await reopen()
  await loaded('Page /b')
  await reopen() // nothing left
  await sleep(300)
  assert.equal((await titles()).length, 4)
  for (let left = 3; left > 1; left--) {
    await ui.run(`[...document.querySelectorAll('.tab')].find(t => /Page .(a|b)$/.test(t.textContent.replace('×', ''))).querySelector('.close').click()`)
    await until('closed again', async () => (await titles()).length === left)
  }
  await ui.run(`document.querySelector('.name').click()`)
  await loaded('ZÖLD Tükörfúrógép')
  step('closed tabs come back, the latest first')

  // Windows of one profile share their pages' process, hence also the port.
  second = await launch(null, { port: 9336, profile })
  const strips = await until('two windows', async () => {
    const all = (await browser.targets()).filter(t => t.title === 'Hellbender UI')
    return all.length === 2 && Promise.all(all.map(browser.connect))
  })
  await until('second window starts empty', async () => {
    const tabs = await Promise.all(strips.map(ui => helpers({ ui }).titles()))
    return tabs.map(t => t.join()).sort().join('|') === 'ZÖLD Tükörfúrógép,Page /third|Új lap'
  })
  await second.stop(true)
  step('a second window does not take over the tabs')

  await browser.stop(true) // killed, as in a crash
  hits.length = 0
  browser = await launch(null, { port: 9336, profile })
  ;({ ui } = browser)
  ;({ found, titles, current, type, press, go, finds } = helpers(browser))
  await until('tabs restored', async () => (await titles()).join() === 'ZÖLD Tükörfúrógép,Page /third')
  await loaded('ZÖLD Tükörfúrógép')
  await until('active tab loads', () => hits.includes('/zold'))
  await sleep(500)
  assert.ok(!hits.includes('/third'))
  await ui.run(`document.querySelectorAll('.name')[1].click()`)
  await until('other tab loads when shown', () => hits.includes('/third'))
  await type('rust')
  await finds('bookmark kept', ['/rust'])
  step('tabs and bookmarks survive a crash, hidden tabs load only when shown')
} finally {
  await second?.stop(true)
  await browser.stop()
  close()
}
