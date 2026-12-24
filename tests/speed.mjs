// Measures how fast the browser starts, opens and shows tabs, and what the ad blocker costs.
// Usage: node tests/speed.mjs start|tabs|requests|idle [hellbender.exe]
// Uses the real filter lists of the installed browser. Run one part at a time: they disturb each other.
import { execFileSync } from 'node:child_process'
import { appendFileSync, copyFileSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { launch, serve, sleep, until } from './driver.mjs'

const [part, exe = 'target/release/hellbender.exe'] = process.argv.slice(2)
const report = (what, values, unit = 'ms') => {
  const sorted = values.toSorted((a, b) => a - b), at = share => sorted[Math.round((sorted.length - 1) * share)].toFixed(0)
  console.log(`${what}: median ${at(0.5)} ${unit}, middle half ${at(0.25)}-${at(0.75)}, all ${at(0)}-${at(1)}, n=${values.length}`)
}

const seen = [] // [path, time] of every request
const { base, close } = await serve((request, response) => {
  seen.push([request.url, Date.now()])
  if (request.url.startsWith('/start')) return response.end(`<title>start</title><p>text</p><script>
    new PerformanceObserver(list => fetch('/painted?' + (performance.timeOrigin + list.getEntries()[0].startTime)))
      .observe({ type: 'paint', buffered: true })
    let n = 0; const probe = setInterval(() => ++n > 150 ? clearInterval(probe)
      : fetch('/speed-test-ad?' + n).then(r => r.status === 403 && clearInterval(probe)), 20)</script>`)
  if (request.url === '/busy') return response.end(`<title>busy</title><canvas id=c></canvas><script>
    const g = c.getContext('2d'); let n = 0
    const draw = () => { for (let i = 0; i < 500; i++) g.fillRect(n++ % 300, i % 150, 2, 2); requestAnimationFrame(draw) }
    draw(); setInterval(() => { for (let i = 0; i < 1e6; i++) n += i % 3 }, 50)</script>`)
  response.end(`<title>${request.url.slice(1)}</title><p>text</p>`)
})
const hit = path => seen.find(([url]) => url.startsWith(path))

const profile = mkdtempSync(join(tmpdir(), 'hellbender-speed-'))
mkdirSync(join(profile, 'filters'))
for (const name of ['easylist.txt', 'easyprivacy.txt', 'hufilter.txt'])
  copyFileSync(join(process.env.LOCALAPPDATA, 'Hellbender', 'filters', name), join(profile, 'filters', name))
appendFileSync(join(profile, 'filters', 'hufilter.txt'), '\n/speed-test-ad?\n')
writeFileSync(join(profile, 'release.json'), '{"tag_name":"v0.0.1"}') // so nobody asks GitHub
// `filters: null` leaves the copied lists alone; their fresh copies are not downloaded again.
const start = (url, port, env = {}) => launch(url, { port, exe, filters: null, profile, env })
const forgetTabs = () => { for (const end of ['', '-wal', '-shm']) rmSync(join(profile, 'pages.db' + end), { force: true }) }

// Processor time so far, in ms, of the program alone and with everything it started.
const cpu = pid => execFileSync('powershell', ['-NoProfile', '-Command', `
  $all = Get-CimInstance Win32_Process; $ids = @(${pid})
  do { $n = $ids.Count; $ids += $all | ? { $_.ParentProcessId -in $ids -and $_.ProcessId -notin $ids } | % { $_.ProcessId } } while ($ids.Count -gt $n)
  $p = $all | ? { $_.ProcessId -in $ids }
  "$((Get-Process -Id ${pid}).TotalProcessorTime.TotalMilliseconds) $((($p | measure KernelModeTime -Sum).Sum + ($p | measure UserModeTime -Sum).Sum) / 10000)"`])
  .toString().trim().split(' ').map(Number)

const parts = {
  async start() {
    const strip = [], page = [], filter = [], leaked = []
    for (let run = 0; run < 12; run++) {
      forgetTabs()
      seen.length = 0
      const began = Date.now()
      const browser = await start(`${base}/start`, 9360)
      await until('page painted', () => hit('/painted'))
      const painted = await until('strip painted', () => browser.ui.run(`performance.timeOrigin + performance.getEntriesByName('first-contentful-paint')[0]?.startTime`))
      await until('filter works', () => Date.now() - (seen.findLast(([url]) => url.startsWith('/speed-test-ad')) ?? hit('/start'))[1] > 700)
      await browser.stop(true)
      if (run === 0) continue // fills the caches
      const ads = seen.filter(([url]) => url.startsWith('/speed-test-ad'))
      strip.push(painted - began)
      page.push(Number(hit('/painted')[0].split('?')[1]) - began)
      filter.push((ads.at(-1) ?? hit('/start'))[1] - began)
      leaked.push(ads.length)
    }
    report('start to tab strip', strip)
    report('start to first page', page)
    report('start to last unfiltered request', filter)
    report('ads let through', leaked, 'requests')
  },

  async tabs() {
    const browser = await start(`${base}/a`, 9361, { HELLBENDER_REST: '1,2' })
    const { ui } = browser
    // Clicks, then waits until the strip shows the result.
    const timed = (click, done) => ui.run(`new Promise(ready => { const began = performance.now()
      new MutationObserver((_, watch) => { if (${done}) { watch.disconnect(); ready(performance.now() - began) } })
        .observe($('tabs'), { childList: true, subtree: true, attributes: true }); ${click} })`)
    try {
      await until('first tab', () => ui.run(`document.querySelector('.active .name')?.textContent === 'a'`))
      const opened = [], shown = [], reloaded = []
      for (let run = 0; run < 12; run++) {
        const count = await ui.run(`document.querySelectorAll('.tab').length`)
        opened.push(await timed(`$('new').click()`, `document.querySelectorAll('.tab').length > ${count}`))
        await sleep(300)
        shown.push(await timed(`document.querySelectorAll('.name')[0].click()`, `document.querySelectorAll('.tab')[0].classList.contains('active')`))
        await sleep(100)
        await ui.run(`document.querySelectorAll('.close')[1].click()`)
        await sleep(300)
      }
      report('new tab', opened); report('switch to a loaded tab', shown)
      await ui.run(`$('new').click()`)
      for (let run = 0; run < 6; run++) {
        await until('released', () => ui.run(`/újratölt/.test(document.querySelectorAll('.name')[0].title)`))
        seen.length = 0
        const began = Date.now()
        await ui.run(`document.querySelectorAll('.name')[0].click()`)
        await until('reloaded', () => hit('/a'))
        reloaded.push(hit('/a')[1] - began)
        await ui.run(`document.querySelectorAll('.name')[1].click()`)
      }
      report('released tab asks for its page', reloaded)
    } finally { await browser.stop(true) }
  },

  async requests() {
    const browser = await start(`${base}/page`, 9362)
    try {
      const tab = await browser.connect(await until('page', async () => (await browser.targets()).find(t => t.url === `${base}/page`)))
      await until('filter works', () => tab.run(`fetch('/speed-test-ad?').then(r => r.status === 403)`))
      const load = `(async () => { const began = performance.now()
        await Promise.all(Array.from({ length: 300 }, (_, i) => fetch('/assets/file-' + i + '.js?v=' + Math.random()).then(r => r.text())))
        return performance.now() - began })()`
      const measure = async what => {
        for (let i = 0; i < 3; i++) await tab.run(load)
        const times = [], [before] = cpu(browser.pid)
        for (let i = 0; i < 15; i++) times.push(await tab.run(load))
        const [after] = cpu(browser.pid)
        report(`300 requests, ${what}`, times)
        console.log(`  our own processor time: ${((after - before) / 15).toFixed(1)} ms per 300 requests`)
      }
      await measure('filtered')
      await browser.ui.run(`$('shield').click()`)
      await until('filter off', () => tab.run(`fetch('/speed-test-ad?').then(r => r.status === 200)`))
      await measure('shield off')
    } finally { await browser.stop(true) }
  },

  async idle() {
    const browser = await start(`${base}/page`, 9363, { HELLBENDER_REST: '3,600' })
    const window = state => execFileSync('powershell', ['-NoProfile', '-Command', `
      Add-Type -Name W -Namespace T -MemberDefinition '[DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int s);'
      [void][T.W]::ShowWindow((Get-Process -Id ${browser.pid}).MainWindowHandle, ${state})`])
    const usage = async what => {
      const [own, all] = cpu(browser.pid), began = Date.now()
      await sleep(8000)
      const [ownNow, allNow] = cpu(browser.pid), took = (Date.now() - began) / 100
      console.log(`${what}: ${((allNow - all) / took).toFixed(1)}% of one processor core, ours ${((ownNow - own) / took).toFixed(2)}%`)
    }
    try {
      await sleep(5000)
      await usage('quiet page')
      await browser.ui.run(`address.value = '${base}/busy'; $('bar').requestSubmit()`)
      await sleep(3000)
      await usage('busy page')
      window(6)
      await sleep(8000)
      await usage('busy page, minimised')
    } finally { await browser.stop(true) }
  },
}

try {
  await parts[part]()
} finally {
  close()
  try { rmSync(profile, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 }) } catch {}
}
