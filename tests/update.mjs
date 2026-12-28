// Updates an installed copy in a temporary folder with one click, from a server of its own.
// Signs with the real key, so it runs only where that is. The registry is not touched.
// Usage: node tests/update.mjs [path to moray.exe]
import assert from 'node:assert/strict'
import { execFileSync, spawn } from 'node:child_process'
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, utimesSync, writeFileSync } from 'node:fs'
import { createServer } from 'node:http'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { KEY, signature } from '../sign.mjs'
import { answer, launch, sleep, step, until } from './driver.mjs'

if (!existsSync(KEY)) {
  console.log('skipped: the key for signing is not on this computer')
  process.exit()
}
const LISTING = 'HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Moray'
const listing = () => { try { return execFileSync('reg', ['query', LISTING, '/s'], { stdio: 'pipe' }).toString() } catch { return '' } }
const listed = listing()

const home = mkdtempSync(join(tmpdir(), 'moray-update-'))
const dir = join(home, 'Programs', 'Moray')
const exe = join(dir, 'moray.exe')
mkdirSync(dir, { recursive: true })
copyFileSync(process.argv[2] ?? 'target/debug/moray.exe', exe)
const old = readFileSync(exe)
const fresh = Buffer.concat([old, Buffer.from('newer')]) // Windows does not mind what follows the program
let files = {}
const server = createServer((request, response) => {
  const file = files[request.url]
  response.writeHead(file ? 200 : 404, { 'Cache-Control': 'no-store', 'Content-Type': file ? 'application/octet-stream' : 'text/html' })
  response.end(file ?? '<title>Kept page</title>')
})
await new Promise(done => server.listen(0, '127.0.0.1', done))
const base = `http://127.0.0.1:${server.address().port}`
const offer = (setup, sig) => { files = { '/latest': '{"tag_name":"v99.1.0"}', '/moray-setup.exe': setup, '/moray-setup.exe.sig': sig } }

const env = { LOCALAPPDATA: home, APPDATA: home, MORAY_UPDATE: base }
let browser, quiet
try {
  offer()
  const profile = mkdtempSync(join(tmpdir(), 'moray-test-'))
  const asked = join(profile, 'release.json'), hoursAgo = Date.now() / 1000 - 2 * 60 * 60
  writeFileSync(asked, '{"tag_name":"v0.0.1"}')
  utimesSync(asked, hoursAgo, hoursAgo)
  browser = await launch(`${base}/page`, { port: 9544, exe, release: null, env, profile })
  const { ui, pid } = browser
  await until('page', () => ui.run(`document.querySelector('.tab .name')?.textContent === 'Kept page' && !$('update').hidden`))
  step('a version that came out since the last answer is offered at the next start')
  const notice = () => ui.run(`$('update').textContent`)
  const refused = async () => {
    await ui.run(`$('update').click()`)
    assert.match(await answer(pid), /99\.1\.0/)
    assert.match(await answer(pid), /nem sikerült/)
    assert.ok(readFileSync(exe).equals(old))
    await until('notice again', async () => /99\.1\.0/.test(await notice()))
  }
  offer(fresh, signature('99.0.0', fresh))
  await refused()
  offer(Buffer.concat([fresh, Buffer.from('!')]), signature('99.1.0', fresh))
  await refused()
  offer(fresh, undefined)
  await refused()
  step('an older, a changed and an unsigned installer are refused')

  quiet = spawn(exe, ['--private'], { stdio: 'inherit', env: { ...process.env, ...env, MORAY_DATA: profile } })
  await sleep(2000)
  offer(fresh, signature('99.1.0', fresh))
  await ui.run(`$('update').click()`)
  await answer(pid)
  await browser.exited
  await until('new program', () => readFileSync(exe).equals(fresh))
  const page = await until('the tab is back', async () =>
    (await browser.targets()).find(target => target.url === `${base}/page`), 25)
  assert.ok(page)
  assert.equal(quiet.exitCode, null)
  step('one click replaces the program, though a private window runs, and brings the tabs back')

  await until('the installer is gone', () => !existsSync(join(profile, 'update')))
  assert.equal(listing(), listed)
  step('nothing is left behind, and another installed copy is left alone')
} finally {
  quiet?.kill()
  execFileSync('powershell', ['-NoProfile', '-Command',
    'Get-Process moray* -ErrorAction SilentlyContinue | Where-Object { $_.Path -and $_.Path.StartsWith($env:DIR) } | Stop-Process -Force; exit 0'], { env: { ...process.env, DIR: home } })
  await browser?.stop()
  server.close()
  try { rmSync(home, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 }) } catch {}
}
process.exit()
