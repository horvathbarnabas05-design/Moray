// Compares the memory of Hellbender and Chrome with the same ten pages open.
// Usage: node tests/ram.mjs [hellbender.exe]
// The sleep and release limits are shortened, so a run takes about two minutes.
import { execFileSync, spawn } from 'node:child_process'
import { mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { launch, sleep, until } from './driver.mjs'

const exe = process.argv[2] ?? 'target/release/hellbender.exe'
const SITES = ['hu.wikipedia.org/wiki/Budapest', 'github.com/servo/servo', 'www.origo.hu', 'telex.hu', 'index.hu',
  'www.youtube.com', 'www.bbc.com/news', 'stackoverflow.com/questions', 'hvg.hu', 'www.reddit.com'].map(s => 'https://' + s)

// Private memory of the program and everything it started.
const memory = pid => execFileSync('powershell', ['-NoProfile', '-Command', `
  $all = Get-CimInstance Win32_Process; $ids = @(${pid})
  do { $n = $ids.Count; $ids += $all | ? { $_.ParentProcessId -in $ids -and $_.ProcessId -notin $ids } | % { $_.ProcessId } } while ($ids.Count -gt $n)
  $p = Get-Process -Id $ids -ErrorAction SilentlyContinue
  '{0:N0} MB private, {1:N0} MB working set, {2} processes' -f (($p | measure PrivateMemorySize64 -Sum).Sum/1MB), (($p | measure WorkingSet64 -Sum).Sum/1MB), @($p).Count`]).toString().trim()
const report = (what, pid) => console.log(what + ':', memory(pid))

const profile = mkdtempSync(join(tmpdir(), 'chrome-ram-'))
const chrome = spawn('C:/Program Files/Google/Chrome/Application/chrome.exe',
  [`--user-data-dir=${profile}`, '--no-first-run', '--no-default-browser-check', ...SITES], { stdio: 'ignore' })
await sleep(30000)
report('Chrome, 10 tabs', chrome.pid)
chrome.kill()
await sleep(2000)
try { rmSync(profile, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 }) } catch {}

const browser = await launch(SITES[0], { port: 9335, exe, filters: null, env: { HELLBENDER_REST: '25,50' } })
const { ui, pid } = browser
const count = rest => ui.run(`[...document.querySelectorAll('.name')].filter(n => ${rest}.test(n.title)).length`)
try {
  for (const site of SITES.slice(1)) {
    await sleep(1200)
    await ui.run(`$('new').click()`)
    await until('blank tab', () => ui.run(`document.querySelector('.active .name').textContent === 'Új lap'`))
    await ui.run(`address.value = '${site}'; $('bar').requestSubmit()`)
  }
  await sleep(8000)
  report(`Hellbender, 10 tabs, ${await count(/alszik/)} asleep`, pid)
  await sleep(18000)
  report(`Hellbender, ${await count(/alszik\)/)} asleep, ${await count(/újratölt/)} released`, pid)
  await sleep(35000)
  report(`Hellbender, ${await count(/alszik\)/)} asleep, ${await count(/újratölt/)} released`, pid)
} finally {
  await browser.stop()
}
