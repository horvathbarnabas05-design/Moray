// All tabs as small pictures: search, jump, close. The pictures never reach the disk.
// Usage: node tests/overview.mjs [path to hellbender.exe]
import assert from 'node:assert/strict'
import { readdirSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { launch, serve, sleep, step, until } from './driver.mjs'

const COLOURS = { '/red': [200, 0, 0], '/green': [0, 160, 0], '/blue': [0, 0, 200] }
const { base, close } = await serve((request, response) => response.end(
  `<title>${request.url.slice(1)}</title><body style="background:rgb(${COLOURS[request.url]})">`))
const browser = await launch(`${base}/red`, { port: 9359 })
const { ui, profile } = browser
const title = () => ui.run(`document.querySelector('.tab.active .name')?.textContent`)
const tiles = () => ui.run(`$('overview').hidden ? null : [...document.querySelectorAll('.tile .caption')].map(c => c.textContent).join()`)
const toggle = () => ui.run(`$('all-tabs').click()`)
const press = key => ui.run(`$('lookup').dispatchEvent(new KeyboardEvent('keydown', { key: '${key}', bubbles: true })); 1`)
const type = text => ui.run(`$('lookup').value = '${text}'; $('lookup').dispatchEvent(new Event('input')); 1`)
// The colour in the middle of a tab's picture.
const colour = name => ui.run(`(async () => {
  const image = [...document.querySelectorAll('.tile')].find(t => t.textContent === '${name}').querySelector('.shot > img')
  if (!image) return null
  await image.decode()
  const pen = Object.assign(document.createElement('canvas'), { width: 1, height: 1 }).getContext('2d')
  pen.drawImage(image, image.naturalWidth / 2, image.naturalHeight / 2, 1, 1, 0, 0, 1, 1)
  return [...pen.getImageData(0, 0, 1, 1).data].slice(0, 3) })()`)
const looks = name => until(`picture of ${name}`, async () =>
  (await colour(name))?.every((value, i) => Math.abs(value - COLOURS['/' + name][i]) < 12))

try {
  await until('red', async () => (await title()) === 'red')
  for (const name of ['green', 'blue']) {
    await sleep(400) // let it paint
    await ui.run(`$('new').click()`)
    await until('new tab', async () => (await title()) === 'Új lap')
    await ui.run(`address.value = '${base}/${name}'; $('bar').requestSubmit()`)
    await until(name, async () => (await title()) === name)
  }
  await sleep(400)
  const height = await ui.run('innerHeight')
  await toggle()
  await until('all three', async () => (await tiles()) === 'red,green,blue')
  assert.ok(await ui.run(`innerHeight > ${height} && document.activeElement === $('lookup')`))
  for (const name of ['red', 'green', 'blue']) await looks(name)
  step('every tab has its own picture')

  await type('GRE')
  await until('one left', async () => (await tiles()) === 'green')
  await type(`${base.slice(-5)}/RE`)
  await until('found by address', async () => (await tiles()) === 'red')
  await type('nothing')
  assert.ok(await ui.run(`!$('none').hidden`))
  await type('re en')
  await press('Enter')
  await until('jumped', async () => (await title()) === 'green' && (await tiles()) === null)
  await until('small again', async () => (await ui.run('innerHeight')) === height)
  step('typing searches titles and addresses, Enter jumps there')

  await toggle()
  await until('open, search empty', async () => (await tiles()) === 'red,green,blue')
  await press('Escape')
  await until('closed', async () => (await tiles()) === null)
  assert.equal(await title(), 'green')
  await toggle()
  await until('open', async () => (await tiles()) === 'red,green,blue')
  await ui.run(`document.querySelectorAll('.tile .remove')[1].click()`)
  await until('green closed, still open', async () => (await tiles()) === 'red,blue')
  await ui.run(`document.querySelector('.tile .show').click()`)
  await until('red', async () => (await title()) === 'red' && (await tiles()) === null)
  step('Escape goes back, a tab can be closed, a click jumps')

  // A visible page underneath would keep running: only the active one may be visible.
  await sleep(500)
  const seen = await Promise.all((await browser.targets()).filter(t => t.url.startsWith(base)).map(async target => {
    const page = await browser.connect(target)
    return [target.title, await page.run('document.visibilityState')]
  }))
  assert.deepEqual(seen.sort(), [['blue', 'hidden'], ['red', 'visible']])
  const pictures = readdirSync(profile, { recursive: true, withFileTypes: true }).filter(file => file.isFile())
    .map(file => join(file.parentPath, file.name)).filter(file => {
      try { return readFileSync(file).subarray(0, 3).equals(Buffer.from([0xff, 0xd8, 0xff])) } catch { return false } // in use
    })
  assert.deepEqual(pictures, [])
  step('pages left behind are hidden, and no picture is on the disk')
} finally {
  await browser.stop()
  close()
}
