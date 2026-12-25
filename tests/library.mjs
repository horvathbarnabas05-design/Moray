// The page of the history and that of the bookmarks: listing, searching, deleting, folders, names, order.
// Usage: node tests/library.mjs [path to moray.exe] [folder for pictures]
import assert from 'node:assert/strict'
import { writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { answer, launch, serve, step, until } from './driver.mjs'

const { base, close } = await serve((request, response) =>
  response.end(request.url === '/evil' ? '<title>&lt;img src=x onerror="window.hacked=1">evil</title>' : `<title>Page ${request.url.slice(1)}</title>text`))
const browser = await launch(`${base}/a`, { port: 9488 })
const { ui, pid, targets } = browser
const texts = selector => ui.run(`[...document.querySelectorAll('${selector}')].map(box => box.textContent)`)
const rows = async id => (await texts(`#${id} .entry .open span:first-child`)).join()
const lists = (id, wanted) => until(`${id}: ${wanted}`, async () => (await rows(id)) === wanted)
const type = (id, text) => ui.run(`$('${id}').value = '${text}'; $('${id}').dispatchEvent(new Event('input'))`)
const click = (id, name, button) => ui.run(`[...document.querySelectorAll('#${id} .entry')].find(row => row.textContent.includes('${name}')).querySelector('${button}').click()`)
const tabs = () => texts('.name')
const picture = async name => {
  if (process.argv[3]) writeFileSync(join(process.argv[3], name + '.png'), Buffer.from((await ui.call('Page.captureScreenshot', {})).data, 'base64'))
}
// Drops the bookmark `name` on the element that `target` finds, `share` of its height from its top.
const drop = (name, target, share = 0.5) => ui.run(`(() => {
  const row = [...document.querySelectorAll('#kept .entry')].find(row => row.textContent.includes('${name}')), to = ${target}
  const { left, top, height } = to.getBoundingClientRect(), data = new DataTransfer
  const fire = (box, type) => box.dispatchEvent(new DragEvent(type, { bubbles: true, cancelable: true, dataTransfer: data, clientX: left + 5, clientY: top + height * ${share} }))
  fire(row, 'dragstart'); fire(to, 'dragover'); fire(to, 'drop'); fire(row, 'dragend')
})()`)
const rowOf = name => `[...document.querySelectorAll('#kept .entry')].find(row => row.textContent.includes('${name}'))`
const folderOf = name => `[...document.querySelectorAll('#folders button')].find(button => button.textContent === '${name}')`

try {
  await until('page a', async () => (await tabs()).join() === 'Page a')
  await ui.run(`$('star').click()`)
  for (const name of ['b', 'c', 'evil']) {
    await ui.run(`address.value = '${base}/${name}'; $('bar').requestSubmit()`)
    await until(name, async () => (await tabs())[0].endsWith(name === 'evil' ? 'evil' : 'Page ' + name))
    if (name !== 'evil') { await ui.run(`$('star').click()`); await until('star', () => ui.run(`$('star').getAttribute('aria-pressed') === 'true'`)) }
  }

  await ui.run(`send('toggle_history')`)
  const evil = '<img src=x onerror="window.hacked=1">evil'
  await lists('visits', `${evil},Page c,Page b,Page a`)
  assert.equal(await ui.run('window.hacked'), undefined)
  assert.match((await texts('#visits h3')).join(), /^Ma, \d{4}/)
  assert.match((await texts('#visits time'))[0], /^\d\d:\d\d$/)
  await until('covers the window', () => ui.run(`innerHeight > 400 && $('site').textContent === 'Előzmények'`))
  await picture('history')
  await type('find-visit', 'PAGE b')
  await lists('visits', 'Page b')
  await click('visits', 'Page b', '.remove')
  assert.equal(await rows('visits'), '')
  assert.equal((await texts('#visits h3')).length, 0)
  await type('find-visit', '')
  await lists('visits', `${evil},Page c,Page a`)
  step('the history is listed by day, can be searched, and loses single pages')

  await ui.run(`[...document.querySelectorAll('#visits .open')].at(-1).dispatchEvent(new MouseEvent('click', { bubbles: true, ctrlKey: true }))`)
  await until('new tab', async () => (await tabs()).length === 2 && (await ui.run(`$('visited').hidden && url === '${base}/a'`)))
  await ui.run(`send('toggle_history')`)
  await until('open again', () => ui.run(`!$('visited').hidden && document.querySelectorAll('#visits .entry').length > 0`))
  await click('visits', 'Page c', '.open')
  await until('same tab', async () => (await tabs()).length === 2 && (await ui.run(`$('visited').hidden && url === '${base}/c'`)))
  step('a line opens the page, with Ctrl in a new tab')

  await ui.run(`send('toggle_history')`)
  await until('open', () => ui.run(`!$('visited').hidden`))
  await ui.run(`$('clear-visits').click()`)
  await answer(pid)
  await until('empty', async () => (await rows('visits')) === '' && (await ui.run(`$('visits').textContent.startsWith('Itt látod majd')`)))
  await ui.run(`$('find-visit').dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))`)
  await until('closed', () => ui.run(`$('visited').hidden`))
  step('all of it can be cleared, and Escape closes the page')

  await ui.run(`send('toggle_bookmarks')`)
  await lists('kept', 'Page a,Page b,Page c') // b left the history, not the bookmarks
  await drop('Page c', rowOf('Page a'), 0.2)
  await lists('kept', 'Page c,Page a,Page b')
  await drop('Page c', rowOf('Page a'), 0.8)
  await lists('kept', 'Page a,Page c,Page b')
  await ui.run(`${rowOf('Page b')}.querySelector('.open').dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowUp', altKey: true, bubbles: true }))`)
  await lists('kept', 'Page a,Page b,Page c')
  step('bookmarks are put in order with the mouse and the keyboard')

  const fill = (name, parent) => ui.run(`$('edit-name').value = '${name}'; ${parent ? `$('edit-parent').value = [...$('edit-parent').options].find(o => o.text.trim() === '${parent}').value;` : ''} $('edit').requestSubmit()`)
  await ui.run(`$('new-folder').click()`)
  await fill('Munka')
  await until('folder', async () => (await texts('#folders button')).join() === 'Könyvjelzők,Munka')
  await ui.run(`$('new-folder').click()`)
  await fill('Rust', 'Munka')
  await until('inner folder', async () => (await texts('#folders button')).join() === 'Könyvjelzők,Munka,Rust')
  await drop('Page c', folderOf('Rust'))
  await lists('kept', 'Page a,Page b')
  await click('kept', 'Page b', '.tool')
  await fill('Őszi terv', 'Munka')
  await lists('kept', 'Page a')
  await ui.run(`${folderOf('Munka')}.click()`)
  await lists('kept', 'Őszi terv')
  await picture('bookmarks')
  await type('find-bookmark', '127.0')
  await lists('kept', 'Page a,Őszi terv,Page c')
  await type('find-bookmark', '')
  step('folders in folders, names of your own, and a search in all of them')

  await click('kept', 'Őszi terv', '.open')
  await until('opened', () => ui.run(`url === '${base}/b' && $('library').hidden`))
  await until('visited', async () => (await tabs()).includes('Page b'))
  await ui.run(`send('toggle_bookmarks')`)
  await lists('kept', 'Őszi terv')
  await ui.run(`$('edit-folder').click(); $('remove-folder').click()`)
  assert.match(await answer(pid), /Könyvjelzők száma: 2$/)
  await until('gone', async () => (await texts('#folders button')).join() === 'Könyvjelzők')
  await lists('kept', 'Page a')
  await click('kept', 'Page a', '.remove')
  await lists('kept', '')
  assert.equal((await targets()).filter(target => target.url.startsWith(base)).length, 2)
  step('a visit keeps the name; a folder goes with what is in it, after a question')
} finally {
  await browser.stop()
  close()
}
