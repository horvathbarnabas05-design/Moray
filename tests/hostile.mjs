// What a hostile web page must not be able to do.
// Usage: node tests/hostile.mjs [path to hellbender.exe]
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { launch, serve, sleep, step, until } from './driver.mjs'

const { base, close } = await serve((request, response) => response.end(request.url === '/spam'
  ? `<title>spam</title><script>for (let i = 0; i < 5; i++) { open('/ad' + i); open('/small' + i, '', 'width=200,height=200') }</script>`
  : `<title>${request.url.slice(1)}</title><h1>page</h1>`))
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
}
if (failures.length) process.exit(1)
