// Drives the real browser over the DevTools protocol against a local site.
// Usage: node tests/smoke.mjs [path to hellbender.exe] [screenshot folder]
import assert from 'node:assert/strict'
import { spawn } from 'node:child_process'
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { createServer } from 'node:http'
import { tmpdir } from 'node:os'
import { join } from 'node:path'

const exe = process.argv[2] ?? 'target/debug/hellbender.exe'
const shots = process.argv[3]
const PORT = 9333
const sleep = ms => new Promise(done => setTimeout(done, ms))

const EVIL = `<img src=x onerror="window.hacked=1"></script>'"`
const escape = text => text.replace(/&/g, '&amp;').replace(/</g, '&lt;')
const hits = []
const site = createServer((request, response) => {
  hits.push(request.url)
  response.setHeader('content-type', 'text/html; charset=utf-8')
  response.end(request.url === '/evil'
    ? `<title>${escape(EVIL)}</title><h1>evil</h1>`
    : request.url === '/news'
    ? `<title>News</title><p id=text>text</p><p class=banner>a</p><p class=promo>b</p>
      <iframe src=/ad/frame></iframe><iframe src=/fine></iframe><img src=/ad/img><script src=/ad/js></script><script src=/fine.js></script>`
    : request.url === '/login'
    ? `<title>Login</title><input type=search><form><input id=u name=user><input id=p type=password></form>`
    : `<title>Page ${request.url}</title><h1>Page ${request.url}</h1><a id=blank target=_blank href=/two>two</a>`)
})
await new Promise(done => site.listen(0, '127.0.0.1', done))
const base = `http://127.0.0.1:${site.address().port}`

const profile = mkdtempSync(join(tmpdir(), 'hellbender-smoke-'))
mkdirSync(join(profile, 'filters'))
for (const name of ['easylist', 'easyprivacy', 'hufilter']) // fresh files, so nothing is downloaded
  writeFileSync(join(profile, 'filters', name + '.txt'), '[Adblock Plus 2.0]\n/ad/*\n##.banner\n127.0.0.1##.promo\n')
const browser = spawn(exe, [`${base}/one`], {
  stdio: 'inherit',
  env: {
    ...process.env,
    HELLBENDER_DATA: profile,
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${PORT}`,
  },
})
const exited = new Promise(done => browser.once('exit', done))

async function until(what, check) {
  let last
  for (const end = Date.now() + 15000; Date.now() < end; await sleep(100)) {
    try { if ((last = await check())) return last } catch (error) { last = error }
  }
  throw new Error(`timed out: ${what} (last: ${last})`)
}

const targets = async () =>
  (await (await fetch(`http://127.0.0.1:${PORT}/json`)).json()).filter(t => t.type === 'page')

async function connect(target) {
  const socket = new WebSocket(target.webSocketDebuggerUrl)
  await new Promise((done, fail) => { socket.onopen = done; socket.onerror = fail })
  const waiting = new Map()
  let next = 0
  socket.onmessage = ({ data }) => {
    const message = JSON.parse(data)
    waiting.get(message.id)?.(message)
    waiting.delete(message.id)
  }
  const call = (method, params = {}) => new Promise((done, fail) => {
    waiting.set(++next, m => m.error ? fail(new Error(m.error.message)) : done(m.result))
    socket.send(JSON.stringify({ id: next, method, params }))
  })
  const run = async expression => {
    const { result, exceptionDetails } = await call('Runtime.evaluate',
      { expression, awaitPromise: true, returnByValue: true, userGesture: true })
    if (exceptionDetails) throw new Error(exceptionDetails.exception?.description ?? exceptionDetails.text)
    return result.value
  }
  return { call, run }
}

async function shoot(page, name) {
  if (!shots) return
  const { data } = await page.call('Page.captureScreenshot')
  writeFileSync(join(shots, `${name}.png`), Buffer.from(data, 'base64'))
}

const page = async path => connect(await until(`page ${path}`, async () =>
  (await targets()).find(t => t.url === base + path)))

try {
  const ui = await connect(await until('tab strip', async () =>
    (await targets()).find(t => t.title === 'Hellbender UI')))
  const titles = () => ui.run(`[...document.querySelectorAll('.name')].map(n => n.textContent)`)
  const current = () => ui.run(`document.querySelector('.active .name')?.textContent`)
  const address = () => ui.run(`document.querySelector('#address').value`)
  const go = text => ui.run(`address.value = ${JSON.stringify(text)}; $('bar').requestSubmit()`)
  const step = name => console.log('ok', name)

  await until('first page', async () => (await current()) === 'Page /one' && (await address()) === `${base}/one`)
  step('start page, title and address')

  const one = await page('/one')
  assert.equal(await one.run('typeof window.ipc'), 'undefined')
  step('pages cannot reach the command channel')

  await one.run(`history.pushState({}, '', '/pushed')`)
  await until('pushState address', async () => (await address()) === `${base}/pushed`)
  step('address follows a page that does not reload')

  await ui.run(`address.value = 'half typed'; address.dispatchEvent(new Event('input')); 1`)
  await one.run(`history.pushState({}, '', '/again'); document.title = 'Renamed'`)
  await until('new title', async () => (await current()) === 'Renamed')
  assert.equal(await address(), 'half typed')
  step('typed text survives page updates')

  await go(`${base}/evil`)
  await until('evil title', async () => (await current()) === EVIL)
  assert.equal(await ui.run('window.hacked'), undefined)
  step('page title is shown as plain text')

  await ui.run(`$('back').click()`)
  await until('went back', async () => (await address()) === `${base}/again`)
  await until('forward enabled', () => ui.run(`!$('forward').disabled`))
  step('back and forward')

  await go(`${base}/one`)
  await until('page one', async () => (await current()) === 'Page /one')
  await (await page('/one')).run(`document.querySelector('#blank').click()`)
  await until('second tab', async () => (await titles()).length === 2 && (await current()) === 'Page /two')
  step('target=_blank opens a tab')
  await shoot(ui, 'ui')

  // Before the popup test: Chromium refuses fullscreen right after a popup.
  const two = await page('/two')
  await two.run('document.documentElement.requestFullscreen()')
  await until('fullscreen', () => two.run('innerHeight === screen.height'))
  await two.run('document.exitFullscreen()')
  await until('left fullscreen', () => two.run('innerHeight < screen.height'))
  step('fullscreen in and out')

  const before = (await targets()).length
  await (await page('/two')).run(`void window.open('/popup', '', 'width=300,height=200')`)
  await until('popup window', async () => (await targets()).length === before + 1)
  assert.equal((await titles()).length, 2)
  const popup = await page('/popup')
  assert.equal(await popup.run('window.opener !== null'), true)
  await popup.run('setTimeout(() => window.close(), 50); 1')
  await until('popup closed', async () => (await targets()).length === before)
  step('sized popup keeps its opener')

  await go(`${base}/ad/page`)
  await until('main page is never blocked', async () => (await current()) === 'Page /ad/page')
  await go(`${base}/news`)
  let news = await page('/news')
  const shown = () => news.run(`['#text', '.banner', '.promo'].map(s => document.querySelector(s).getClientRects().length).join('')`)
  await until('ads hidden', async () => (await shown()) === '100')
  const ads = () => hits.filter(url => url.startsWith('/ad/') && url !== '/ad/page').sort().join()
  assert.equal(ads(), '')
  assert.ok(hits.includes('/fine') && hits.includes('/fine.js'))
  step('ads are blocked and hidden, the rest loads')
  await shoot(ui, 'shield')
  await ui.run(`$('shield').click()`)
  await until('ads allowed', async () => ads() === '/ad/frame,/ad/img,/ad/js' && (await shown()) === '111')
  await ui.run(`$('shield').click()`)
  await until('ads hidden again', async () => (await shown()) === '100')
  step('blocking can be switched off for a site')

  await go(`${base}/login`)
  const login = await page('/login')
  const field = id => login.run(`document.querySelector('#${id}').value`)
  const notice = text => until(text, async () => (await ui.run(`$('notice').textContent`)).includes(text))
  await ui.run(`$('key').click()`)
  await notice('nincs mentett')
  await ui.run(`$('save').click()`)
  await notice('Nem találtam')
  await login.run(`u.value = 'teszt'; p.value = 'a"b</script>é'; 1`)
  await ui.run(`$('save').click()`)
  await notice('mentve')
  await login.run(`u.value = p.value = ''; addEventListener('input', () => window.told = 1); 1`)
  await shoot(ui, 'passwords')
  await ui.run(`document.querySelector('#logins button').click()`)
  await until('filled', async () => (await field('p')) === 'a"b</script>é' && (await field('u')) === 'teszt')
  assert.equal(await login.run('window.told'), 1)
  await ui.run(`$('key').click()`)
  step('password is saved and filled on click')

  await ui.run(`location.href = ${JSON.stringify(base)}; 1`).catch(() => {})
  await sleep(500)
  assert.equal(await ui.run('document.title'), 'Hellbender UI')
  step('tab strip cannot be navigated away')

  await ui.run(`$('new').click()`)
  await until('blank tab', async () => (await titles()).length === 3 && (await address()) === '')
  step('new tab')

  for (let left = 3; left > 0; left--) {
    await ui.run(`document.querySelector('.active .close').click()`).catch(() => {})
    if (left > 1) await until('tab closed', async () => (await titles()).length === left - 1)
  }
  assert.equal(await Promise.race([exited, sleep(10000).then(() => 'still running')]), 0)
  step('closing the last tab exits')
} finally {
  browser.kill()
  site.close()
  await sleep(1000) // WebView2 lets go of the profile a moment after exit
  try { rmSync(profile, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 }) } catch {}
}
