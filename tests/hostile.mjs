// What a hostile web page must not be able to do.
// Usage: node tests/hostile.mjs [path to hellbender.exe]
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import { pathToFileURL } from 'node:url'
import { launch, serve, sleep, step, until } from './driver.mjs'

const { base, close } = await serve((request, response) => response.end(request.url === '/spam'
  ? `<title>spam</title><script>for (let i = 0; i < 5; i++) { open('/ad' + i); open('/small' + i, '', 'width=200,height=200') }</script>`
  : `<title>${request.url.slice(1)}</title><h1>page</h1>`))
const folder = fs.mkdtempSync(path.join(os.tmpdir(), 'hellbender-hostile-'))
const local = path.join(folder, 'local.html')
fs.writeFileSync(local, '<title>local</title><a href="file://127.0.0.1/hellbender-none/a.html">share</a>')
const browser = await launch(`${base}/spam`, { port: 9339 })
const { ui, targets, connect } = browser
const failures = []
const check = (name, test) => test().then(() => step(name), error => { failures.push(name); console.log('FAILED', name, '-', error.message.split('\n')[0]) })

try {
  const tabs = () => ui.run(`document.querySelectorAll('.tab').length`)
  await until('spam page', () => ui.run(`document.querySelector('.name').textContent === 'spam'`))

  await check('a page cannot open windows or tabs by itself', async () => {
    await sleep(1500)
    assert.equal(await tabs(), 1)
    assert.equal((await targets()).length, 2)
  })

  const page = await connect((await targets()).find(t => t.url === `${base}/spam`))
  await check('a click cannot send a new tab to a local file', async () => {
    await page.run(`void open('file:///C:/Windows/win.ini')`)
    await page.run(`{ const link = document.createElement('a'); link.href = 'file:///C:/Windows/win.ini'; link.target = '_blank'; link.click() }`)
    await sleep(1500)
    assert.deepEqual((await targets()).filter(t => t.url.startsWith('file:')), [])
  })

  await check('a click cannot open a page that hides where it comes from', async () => {
    const before = await tabs()
    await page.run(`void open('data:text/html,<title>your bank</title>')`)
    await sleep(1000)
    assert.equal(await tabs(), before)
  })

  await check('an unencrypted site is marked, this computer is not', async () => {
    const mark = () => ui.run(`getComputedStyle(document.getElementById('insecure')).display`)
    assert.equal(await mark(), 'none')
    await page.run(`void open(${JSON.stringify(base.replace('127.0.0.1', 'plain.localhost') + '/plain')})`)
    await until('mark', async () => (await mark()) !== 'none')
    await ui.run(`document.querySelector('.active .close').click()`)
    await until('no mark', async () => (await mark()) === 'none')
  })

  await check('a local page cannot lead to a network share', async () => {
    const go = address => ui.run(`{ const a = document.getElementById('address'); a.focus(); a.value = ${JSON.stringify(address)}; a.dispatchEvent(new Event('input')); document.getElementById('bar').requestSubmit() }`)
    await page.run(`void open('/holder')`)
    await until('holder', async () => (await targets()).some(t => t.url === base + '/holder'))
    await go(pathToFileURL(local).href)
    const target = await until('local page', async () => (await targets()).find(t => t.title === 'local'))
    const file = await connect(target)
    await file.run(`document.querySelector('a').click()`)
    await sleep(1500)
    assert.equal(await file.run('document.title'), 'local')
    await ui.run(`document.querySelector('.active .close').click()`)
    await sleep(300)
  })

  await check('a click can still open a normal tab', async () => {
    const before = await tabs()
    await page.run(`void open('/wanted')`)
    await until('tab', async () => (await tabs()) === before + 1)
  })

  await check("the engine's own protection stays on", async () => {
    const engine = execFileSync('powershell', ['-NoProfile', '-Command',
      `(Get-CimInstance Win32_Process -Filter "ParentProcessId=${browser.pid}").CommandLine`]).toString()
    assert.match(engine, /--disable-features=msWebOOUI/) // the right process
    assert.doesNotMatch(engine, /SmartScreen|no-user-gesture-required/)
  })

  await check('nothing replaces the tab strip', async () => {
    await ui.call('Page.enable')
    await ui.call('Page.navigate', { url: 'data:text/html,<title>owned</title>' }).catch(() => {})
    await sleep(500)
    assert.equal(await ui.run('document.title'), 'Hellbender UI')
  })
} finally {
  await browser.stop()
  close()
  fs.rmSync(folder, { recursive: true })
}
if (failures.length) process.exit(1)
