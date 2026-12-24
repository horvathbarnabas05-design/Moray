// The reading list: a tab goes on it and closes, and waits on the start page until it is opened.
// Usage: node tests/later.mjs [path to hellbender.exe]
import assert from 'node:assert/strict'
import { choose, launch, serve, step, until } from './driver.mjs'

const { base, close } = await serve((request, response) => response.end(`<title>${request.url.slice(1)}</title>`))
let browser = await launch(`${base}/a`, { port: 9358 })
const { profile } = browser
let { ui } = browser
const titles = () => ui.run(`[...document.querySelectorAll('.name')].map(n => n.textContent).join()`)
const list = () => ui.run(`$('start').hidden ? null : [...document.querySelectorAll('.later .page')].map(p => p.firstChild.textContent).join()`)
const shows = (what, tabs, pages) => until(what, async () => (await titles()) === tabs && (await list()) === pages)
const open = async name => {
  await ui.run(`$('new').click()`)
  await until('new tab', async () => (await titles()).split(',').includes('Új lap'))
  await ui.run(`address.value = '${base}/${name}'; $('bar').requestSubmit()`)
  await until(name, async () => (await titles()).split(',').includes(name))
}

try {
  await until('a', async () => (await titles()) === 'a')
  await open('b')
  for (let tries = 1; ; tries++) { // another window can close the menu
    await ui.run(`document.querySelectorAll('.tab')[0].dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true })); 1`)
    try { await choose(browser.pid, 4); break } catch (error) { if (tries === 3) throw error }
  }
  await until('a closed', async () => (await titles()) === 'b')
  await ui.run(`send('save_later', { id: Number(document.querySelector('.tab').dataset.id) })`)
  await shows('both listed, the window stays', 'Új lap', 'b,a')
  step('saved tabs close and wait on the start page')

  await ui.run(`send('forget', { url: '${base}/a', text: '' }); send('close_suggestions')`)
  await browser.stop(true)
  browser = await launch(null, { port: 9358, profile })
  ui = browser.ui
  await shows('kept', 'Új lap', 'b,a')
  step('the list survives a restart and forgetting the history')

  await ui.run(`document.querySelector('.later .page').click()`)
  await until('b', async () => (await titles()) === 'b')
  await ui.run(`$('new').click()`)
  await shows('b is gone', 'b,Új lap', 'a')
  await ui.run(`document.querySelector('.later .remove').click()`)
  await shows('empty', 'b,Új lap', '')
  assert.ok(!(await ui.run(`$('lists').textContent`)).includes('Olvasólista'))
  step('opening or removing a page takes it off the list')
} finally {
  await browser.stop()
  close()
}
