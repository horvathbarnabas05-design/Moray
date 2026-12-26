// Selected text can be highlighted, with a note, and is there again when the page returns.
// Usage: node tests/marks.mjs [path to moray.exe] [folder for pictures]
import assert from 'node:assert/strict'
import { writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { clickPageMenu, launch, serve, step, until } from './driver.mjs'

const { base, close } = await serve((request, response) => response.end(request.url === '/late'
  ? `<title>Late</title><script>setTimeout(() => { document.body.innerHTML = '<p>It came later.' }, 600)</script>`
  : `<title>Reef</title><body style="margin:20px"><h1 style="margin:0;height:60px">The eel</h1><p id="one" style="margin:0;font:20px/30px serif">The eel  waits <b>in its
    hole</b> all day.</p><p id="two">The eel waits at night too.</p><div style="height:3000px"></div><p id="end">Far below.`))
const start = profile => launch(`${base}/reef`, { port: 9502, ...(profile && { profile }) })
let browser = await start()
try {
  const { profile } = browser
  const page = async path => browser.connect(await until(path, async () => (await browser.targets()).find(target => target.url === base + path)))
  const drawn = tab => tab.run(`[...CSS.highlights.get('moray') ?? []].map(range => range.toString().replace(/\\s+/g, ' ')).join('|')`)
  const select = (tab, from, to) => tab.run(`{ const range = new Range; range.setStart(${from}); range.setEnd(${to}); getSelection().removeAllRanges(); getSelection().addRange(range) }`)
  const list = () => browser.ui.run(`[...$('passages').querySelectorAll('.passage')].map(row => row.querySelector('.quote').textContent + ':' + row.querySelector('textarea').value).join('|')`)
  const strip = () => until('strip', () => browser.ui.run(`!!document.querySelector('.tab')`))

  await strip()
  let reef = await page('/reef')
  await until('loaded', () => reef.run(`!!document.getElementById('end')`))
  await browser.ui.run(`send('mark', { note: false })`)
  // The second of three places with these words, over two elements.
  await select(reef, `document.getElementById('one').firstChild, 4`, `document.querySelector('b').firstChild, 6`)
  const right = type => reef.call('Input.dispatchMouseEvent', { type, x: 60, y: 100, button: 'right', clickCount: 1 })
  await right('mousePressed')
  await right('mouseReleased')
  clickPageMenu(browser.pid, 60, 26) // its first row
  await until('one', async () => await drawn(reef) === 'eel waits in its')
  assert.equal(await reef.run(`document.getElementById('one').innerHTML.includes('mark')`), false, 'the page is unchanged')
  await select(reef, `document.getElementById('two').firstChild, 4`, `document.getElementById('two').firstChild, 13`)
  await browser.ui.run(`send('mark', { note: true })`)
  await until('its note', () => browser.ui.run(`!$('marks').hidden && document.activeElement.tagName === 'TEXTAREA'`))
  assert.equal(await list(), 'eel waits in its:|eel waits:')
  await browser.ui.run(`document.activeElement.value = 'at night'; document.activeElement.dispatchEvent(new Event('input'))`)
  if (process.argv[3]) writeFileSync(join(process.argv[3], 'marks.png'), Buffer.from((await browser.ui.call('Page.captureScreenshot')).data, 'base64'))
  step('what is selected is highlighted, and a note can be added')

  await browser.ui.run(`send('toggle_marks')`)
  await until('closed, and so the note was taken before', () => browser.ui.run(`$('marks').hidden`)) // stop() kills it
  await browser.stop(true)
  browser = await start(profile)
  await strip()
  reef = await page('/reef')
  await until('both', async () => await drawn(reef) === 'eel waits in its|eel waits')
  assert.equal(await reef.run(`[...CSS.highlights.get('moray')][1].startContainer.parentElement.id`), 'two', 'at its own place')
  await browser.ui.run(`send('toggle_marks')`)
  await until('list', async () => await list() === 'eel waits in its:|eel waits:at night')
  await browser.ui.run(`$('find-mark').value = 'NIGHT'; showPassages()`)
  assert.equal(await list(), 'eel waits:at night')
  step('both are there again after a restart, each at its place')

  await browser.ui.run(`$('passages').querySelector('.remove').click()`)
  await until('one left', async () => await drawn(reef) === 'eel waits in its')
  await browser.ui.run(`$('find-mark').value = ''; showPassages(); $('passages').querySelector('.remove').click()`)
  await until('none left', async () => await drawn(reef) === '' && await list() === '')
  step('deleted in the list, the colour goes from the page')

  await browser.ui.run(`send('toggle_marks')`)
  await until('back', () => browser.ui.run(`$('marks').hidden`))
  await browser.ui.run(`go('${base}/late')`)
  let late = await page('/late')
  await until('its text', () => late.run(`document.querySelector('p')?.textContent === 'It came later.'`))
  await select(late, `document.querySelector('p').firstChild, 3`, `document.querySelector('p').firstChild, 13`)
  await browser.ui.run(`send('mark', { note: false })`)
  await until('late', async () => await drawn(late) === 'came later')
  await late.run(`location.reload()`)
  await until('again', async () => await late.run(`document.querySelector('p') && 1`) && await drawn(late) === 'came later')
  step('a page that builds itself has them too')

  await browser.ui.run(`go('${base}/reef')`)
  reef = await page('/reef')
  await until('text', () => reef.run(`!!document.getElementById('end')`))
  await select(reef, `document.getElementById('end').firstChild, 0`, `document.getElementById('end').firstChild, 9`)
  await browser.ui.run(`send('mark', { note: false })`)
  await until('end', async () => await drawn(reef) === 'Far below')
  await browser.ui.run(`go('${base}/late')`)
  await page('/late')
  await browser.ui.run(`send('toggle_marks')`)
  await until('list', async () => (await list()).includes('Far below'))
  await browser.ui.run(`[...$('passages').querySelectorAll('.quote')].find(quote => quote.textContent === 'Far below').click()`)
  reef = await browser.connect(await until('reef', async () => (await browser.targets()).find(target => target.url.startsWith(base + '/reef'))))
  await until('scrolled', () => reef.run(`scrollY > 1000`))
  await until('drawn', async () => await drawn(reef) === 'Far below')
  assert.equal(await reef.run(`location.href`), `${base}/reef`)
  step('the list leads to the place on the page')
} finally {
  await browser.stop()
  close()
}
