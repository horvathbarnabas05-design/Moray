// Imports bookmarks from a made-up Chrome profile, clicking the real dialogs.
// Usage: node tests/import.mjs [path to hellbender.exe]
import assert from 'node:assert/strict'
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { answer, launch, step, until } from './driver.mjs'

const home = mkdtempSync(join(tmpdir(), 'hellbender-import-'))
const profile = join(home, 'Google/Chrome/User Data/Default')
mkdirSync(profile, { recursive: true })
const file = join(profile, 'Bookmarks')
const url = (name, url) => ({ type: 'url', name, url })
writeFileSync(file, JSON.stringify({ roots: { bookmark_bar: { type: 'folder', name: 'Bar', children: [
  url('Ünnepi menü', 'https://a.test/'), { type: 'folder', name: 'F', children: [url('Beigli', 'https://b.test/')] }] } } }))

const browser = await launch(null, { port: 9342, env: { LOCALAPPDATA: home } })
try {
  const { ui, pid } = browser
  const found = () => ui.run(`[...document.querySelectorAll('#found [role=option] .title')].map(n => n.textContent).join()`)
  const press = async () => {
    await ui.run(`window.focusAddress()`)
    await until('command', () => ui.run(`!!document.querySelector('.import_bookmarks')`))
    await ui.run(`document.querySelector('.import_bookmarks').click()`)
  }
  const type = text => ui.run(`address.value = '${text}'; address.dispatchEvent(new Event('input')); 1`)

  await press()
  assert.match(await answer(pid), /^2 könyvjelzőt találtam/)
  assert.match(await answer(pid), /^2 új könyvjelző/)
  await type('ünnepi')
  await until('found', async () => (await found()) === 'Ünnepi menü')
  step('bookmarks come over and can be searched, even into an empty browser')

  await press()
  await answer(pid)
  assert.match(await answer(pid), /^0 új könyvjelző/)
  step('a second import adds nothing')

  writeFileSync(file, 'damaged')
  await press()
  assert.match(await answer(pid), /^Nem tudtam átvenni/)
  await type('beigli')
  await until('still works', async () => (await found()) === 'Beigli')
  step('a damaged file is reported and changes nothing')
} finally {
  await browser.stop()
  rmSync(home, { recursive: true, force: true })
}
