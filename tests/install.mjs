// Installs from the setup file and removes it again, clicking the real dialogs.
// Folders are temporary, but the registry is the real one, so an installed Moray stops the test.
// Usage: node tests/install.mjs [path to moray.exe]; with MORAY_LANGUAGE=en it expects the English texts
import assert from 'node:assert/strict'
import { execFileSync, spawn } from 'node:child_process'
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { answer, sleep, step, until } from './driver.mjs'

const texts = process.env.MORAY_LANGUAGE === 'en' ? [/^Install Moray \d/, /^Remove Moray\?/, /^Moray has been removed/]
  : [/^Telepíted a Moray/, /^Eltávolítod/, /^A Moray böngészőt eltávolítottam/]
const LISTING = 'HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Moray'
const CLIENT = 'HKCU\\Software\\Clients\\StartMenuInternet\\Moray'
const known = key => { try { return execFileSync('reg', ['query', key, '/s'], { stdio: 'pipe' }).toString() } catch { return '' } }
if (known(LISTING) || known(CLIENT)) {
  console.log('skipped: Moray is registered on this computer')
  process.exit()
}

const home = mkdtempSync(join(tmpdir(), 'moray-install-'))
const setup = join(home, 'moray-setup (1).exe')
copyFileSync(process.argv[2] ?? 'target/debug/moray.exe', setup)
const exe = join(home, 'Programs', 'Moray', 'moray.exe')
const shortcut = join(home, 'Microsoft', 'Windows', 'Start Menu', 'Programs', 'Moray.lnk')
const data = join(home, 'data')
mkdirSync(join(data, 'filters'), { recursive: true })
const start = (file, ...args) => spawn(file, args, { stdio: 'inherit', env: { ...process.env,
  LOCALAPPDATA: home, APPDATA: home, MORAY_DATA: data, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: '--remote-debugging-port=9346' } })
const powershell = script => execFileSync('powershell', ['-NoProfile', '-Command', script], { env: { ...process.env, EXE: exe, LNK: shortcut } }).toString().trim()
const stopInstalled = () => powershell('Get-Process moray -ErrorAction SilentlyContinue | Where-Object Path -eq $env:EXE | Stop-Process -Force; exit 0')
const running = async () => (await (await fetch('http://127.0.0.1:9346/json')).json()).some(t => t.title === 'Moray UI')

try {
  assert.match(await answer(start(setup).pid), texts[0])
  await until('installed browser', running)
  assert.equal(powershell('(New-Object -ComObject WScript.Shell).CreateShortcut($env:LNK).TargetPath').toLowerCase(), exe.toLowerCase())
  assert.ok(known(LISTING).includes(`"${exe}" --uninstall`))
  assert.ok(known(CLIENT).includes(exe))
  step('setup installs, adds the shortcut and starts the browser')

  const remover = start(exe, '--uninstall')
  assert.match(await answer(remover.pid), texts[1])
  await sleep(300)
  assert.ok(known(LISTING) && existsSync(shortcut))
  stopInstalled() // both the browser and the waiting remover
  step('nothing is removed while the browser is open')

  await sleep(1000)
  const again = start(setup)
  await answer(again.pid)
  await until('updated browser', running)
  stopInstalled()
  step('installing over an older copy works')

  await sleep(1000)
  const last = start(exe, '--uninstall')
  await answer(last.pid)
  assert.match(await answer(last.pid), texts[2])
  await until('files gone', () => !existsSync(join(home, 'Programs', 'Moray')))
  assert.ok(!existsSync(shortcut) && !known(LISTING) && !known(CLIENT))
  assert.ok(existsSync(join(data, 'pages.db')))
  step('removal leaves only the browsing data')
} finally {
  stopInstalled()
  // Someone may have installed the real one while this ran, so remove only entries that name our folder.
  if (known(LISTING).includes(exe)) execFileSync('reg', ['delete', LISTING, '/f'], { stdio: 'ignore' })
  if (known(CLIENT).includes(exe)) execFileSync(process.argv[2] ?? 'target/debug/moray.exe', ['--unregister'])
  await sleep(1000)
  try { rmSync(home, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 }) } catch {}
}
