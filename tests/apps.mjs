// A site gets a window, an icon and a shortcut of its own, and loses them again. The Start menu is a temporary folder.
// Usage: node tests/apps.mjs [path to hellbender.exe] [screenshot folder]
import assert from 'node:assert/strict'
import { execFileSync, spawn } from 'node:child_process'
import { existsSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { answer, choose, launch, serve, sleep, step, until } from './driver.mjs'

const icon = '<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64"><rect width="64" height="64" fill="#0a0"/></svg>'
const manifest = { short_name: ' Pos\u202Eta: <1> ', start_url: '/inbox?x="y z', icons: [{ src: '/icon.svg', sizes: 'any' }, { src: '/none.png', sizes: '512x512' }] }
const { base, hits, close } = await serve((request, response) => {
  if (request.url === '/app.json') return response.end(JSON.stringify(manifest))
  if (request.url === '/icon.svg') return response.setHeader('content-type', 'image/svg+xml').end(icon)
  if (request.url === '/none.png') return response.writeHead(404).end()
  response.end(`<title>Mail ${request.url.slice(1, 6)}</title><link rel=manifest href=/app.json>
    <a id=out href="/other" target=_blank>new</a><a id=in href="/next">here</a><script>document.cookie ||= 'in=1; max-age=999'</script>`)
})
const start = mkdtempSync(join(tmpdir(), 'hellbender-start-')), port = 9379
const folder = join(start, 'Microsoft', 'Windows', 'Start Menu', 'Programs', 'Hellbender alkalmazások')
const browser = await launch(`${base}/page`, { port, env: { APPDATA: start } })
const { ui, profile, pid, targets, connect } = browser
const exe = process.argv[2] ?? 'target/debug/hellbender.exe'
const env = { ...process.env, APPDATA: start, HELLBENDER_DATA: profile, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port}` }
const menu = async nth => {
  for (let tries = 1; ; tries++) {
    await ui.run(`$('more').click()`)
    try { return await choose(pid, nth) } catch (error) { if (tries === 3) throw error }
  }
}
let app
try {
  await until('page', () => ui.run(`document.querySelector('.active .name')?.textContent === 'Mail page'`))
  await menu(8)
  const question = await answer(pid)
  assert.match(question, /„Posta 1”/) // nothing that is no name, or turns the text around
  assert.match(question, /Webhely: 127\.0\.0\.1/)
  assert.match(await answer(pid), /^Kész/)
  assert.deepEqual(readdirSync(folder), ['Posta 1.lnk'])
  const [target, args, picture] = execFileSync('powershell', ['-NoProfile', '-Command',
    `[Console]::OutputEncoding = [Text.Encoding]::UTF8; $l = (New-Object -ComObject WScript.Shell).CreateShortcut((Get-ChildItem -LiteralPath $env:DIR)[0].FullName); $l.TargetPath; $l.Arguments; $l.IconLocation`],
    { env: { ...process.env, DIR: folder } }).toString().trim().split(/\r?\n/)
  assert.match(target, /hellbender\.exe$/i)
  assert.equal(args, `--app=${base}/inbox?x=%22y%20z`)
  const ico = readFileSync(picture.replace(/,0$/, ''))
  const colour = await ui.run(`(async () => { const i = new Image; i.src = 'data:image/png;base64,${ico.subarray(22).toString('base64')}'; await i.decode()
    const c = document.createElement('canvas').getContext('2d'); c.drawImage(i, 0, 0); return [i.width, ...c.getImageData(128, 128, 1, 1).data].join() })()`)
  assert.equal(colour, '256,0,170,0,255')
  step('the site gets a shortcut with its own name, address and icon')

  app = spawn(exe, [args], { stdio: 'inherit', env })
  const exited = new Promise(done => app.once('exit', done))
  const strip = await until('app window', async () => {
    for (const target of (await targets()).filter(t => t.title === 'Hellbender UI')) {
      const found = await connect(target)
      if (await found.run(`document.documentElement.classList.contains('app')`)) return found
      found.close()
    }
  })
  const head = () => strip.run(`$('app').innerText.trim().replace(/\\s+/g, ' ')`)
  await until('title and site', async () => (await head()) === `Mail inbox ${base.slice(7)}`)
  assert.equal(await strip.run(`innerHeight / devicePixelRatio <= 41 && !$('bar').offsetHeight && !$('tabs').offsetHeight && !!$('close').offsetWidth`), true)
  if (process.argv[3]) writeFileSync(join(process.argv[3], 'app.png'), Buffer.from((await strip.call('Page.captureScreenshot')).data, 'base64'))
  assert.equal(execFileSync('powershell', ['-NoProfile', '-Command', `(Get-Process -Id ${app.pid}).MainWindowTitle`]).toString().trim(), 'Posta 1')
  const page = await connect((await targets()).find(t => t.url.includes('/inbox')))
  assert.equal(await page.run('document.cookie'), 'in=1')
  step('it opens in a window without tabs or address bar, with the login of the browser')

  // With the rights of a real click, or the engine opens no window.
  const click = id => page.call('Runtime.evaluate', { expression: `document.querySelector('${id}').click()`, userGesture: true })
  await click('#in')
  await until('same window', async () => /^Mail next/.test(await head()))
  await until('a way back', () => strip.run(`!$('app-back').disabled`))
  await strip.run(`$('app-back').click()`)
  await until('back', async () => /^Mail inbox/.test(await head()))
  await click('#out')
  await until('new tab in the browser', () => ui.run(`[...document.querySelectorAll('.name')].some(n => n.textContent === 'Mail other')`))
  assert.match(await head(), /^Mail inbox/)
  step('new windows open in the browser')

  await strip.run(`$('close').click()`).catch(() => {})
  await exited
  app = null
  await ui.run(`document.querySelector('.name').click()`)
  await sleep(500)
  await menu(8)
  assert.match(await answer(pid), /^Törlöd a\(z\) „Posta 1”/)
  await until('gone', () => !existsSync(folder) && !readdirSync(join(profile, 'apps')).length)
  step('closing it leaves the browser alone, and it can be removed')
} finally {
  app?.kill()
  await browser.stop()
  rmSync(start, { recursive: true, force: true })
  close()
}
