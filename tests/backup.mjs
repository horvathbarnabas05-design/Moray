// A backup of one profile, locked with a password, restored into another one.
// Usage: node tests/backup.mjs [path to moray.exe] [screenshot folder]
import assert from 'node:assert/strict'
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { answer, giveFile, launch, serve, sleep, step, until } from './driver.mjs'

const { base, close } = await serve((request, response) => response.end('<title>Page</title>text'))
const folder = mkdtempSync(join(tmpdir(), 'moray-backup-'))
const file = join(folder, 'mine.moray'), csv = join(folder, 'in.csv')
writeFileSync(csv, 'name,url,username,password,note\na,https://bolt.test/,anna,titok-egy,\n')

const start = () => launch(`${base}/`, { port: 9545 })
const openTopic = async (ui, name) => {
  if (await ui.run(`$('settings').hidden`)) await ui.run(`send('toggle_settings')`)
  await until('settings', () => ui.run(`!$('settings').hidden`))
  await ui.run(`$('topics').querySelector('[data-topic=topic-${name}]').click()`)
}
const type = (ui, id, text) => ui.run(`$('${id}').value = '${text}'; $('${id}').dispatchEvent(new Event('change', { bubbles: true })); 1`)
const logins = ui => ui.run(`[...document.querySelectorAll('.login')].map(row => row.firstChild.innerText.replace('\\n', ' ')).join('|')`)
const theme = async ui => ui.run(`choice('theme') + choice('sleep')`)

let browser = await start()
try {
  let { ui, pid } = browser
  await until('page', () => ui.run(`address.value.length > 0 || document.querySelector('.active .name').textContent === 'Page'`))
  await ui.run(`send('toggle_bookmark')`)
  await openTopic(ui, 'passwords')
  await ui.run(`$('import-passwords').click()`)
  await giveFile([pid], csv)
  await until('login', async () => (await logins(ui)) === 'bolt.test anna')
  await ui.run(`setChoice('theme', 'dark'); setChoice('sleep', '15'); $('sleep').dispatchEvent(new Event('change', { bubbles: true }))`)
  await until('chosen', async () => (await theme(ui)) === 'dark15')

  await openTopic(ui, 'backup')
  const note = () => ui.run(`$('backup-note').textContent`)
  await type(ui, 'backup-word', 'short')
  await ui.run(`$('save-backup').click()`)
  assert.match(await note(), /8 karakter/)
  await type(ui, 'backup-word', 'hosszú jelszó')
  await type(ui, 'backup-again', 'hosszu jelszó')
  await ui.run(`$('save-backup').click()`)
  assert.match(await note(), /nem egyezik/)
  await type(ui, 'backup-again', 'hosszú jelszó')
  if (process.argv[3]) writeFileSync(join(process.argv[3], 'backup.png'), Buffer.from((await ui.call('Page.captureScreenshot')).data, 'base64'))
  await ui.run(`$('save-backup').click()`)
  await giveFile([pid], file)
  assert.match(await answer(pid), /^A mentés elkészült/)
  const bytes = readFileSync(file)
  assert.ok(!existsSync(join(folder, 'mine.tmp')))
  for (const secret of ['titok-egy', 'bolt.test', 'anna', base, 'jelszó'])
    assert.ok(!bytes.includes(secret) && !bytes.includes(Buffer.from(secret).toString('base64').slice(0, -4)), secret)
  await openTopic(ui, 'look')
  await openTopic(ui, 'backup')
  assert.equal(await ui.run(`$('backup-word').value + $('backup-again').value`), '')
  step('a backup is made, and nothing in it can be read')
  await browser.stop()

  browser = await start()
  ;({ ui, pid } = browser)
  await until('window', () => ui.run(`!!document.querySelector('.tab')`))
  await openTopic(ui, 'backup')
  const restore = async password => {
    await type(ui, 'restore-word', password)
    await ui.run(`$('restore-backup').click()`)
    await giveFile([pid], file)
    assert.match(await answer(pid), /^Visszatöltöd/)
    return answer(pid)
  }
  assert.match(await restore('hosszu jelszó'), /A jelszó nem jó/)
  assert.notEqual(await theme(ui), 'dark15')
  await openTopic(ui, 'passwords')
  await sleep(500)
  assert.equal(await logins(ui), '')
  step('a wrong password changes nothing')

  await openTopic(ui, 'backup')
  assert.match(await restore('hosszú jelszó'), /^A mentés visszatöltve/)
  await until('settings back', async () => (await theme(ui)) === 'dark15')
  await openTopic(ui, 'passwords')
  await until('login back', async () => (await logins(ui)) === 'bolt.test anna')
  await ui.run(`send('toggle_bookmarks')`)
  await until('bookmark back', () => ui.run(`$('kept').textContent.includes('Page')`))
  step('the right one brings settings, logins and bookmarks back at once')

  const { profile } = browser
  await browser.stop(true)
  browser = await launch(`${base}/`, { port: 9545, profile })
  await until('restart', () => browser.ui.run(`!!document.querySelector('.tab')`))
  await openTopic(browser.ui, 'look')
  await until('still', async () => (await theme(browser.ui)) === 'dark15')
  step('they are still there after a restart')
} finally {
  await browser.stop()
  rmSync(folder, { recursive: true, force: true })
  close()
}
