// Zoom that belongs to a site, and the offer to save a password.
// Usage: node tests/sites.mjs [path to hellbender.exe] [screenshot folder]
import assert from 'node:assert/strict'
import { writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { launch, serve, sleep, step, until } from './driver.mjs'

const FORM = `<input id=u type=email><input id=p type=password><button id=go>Belépés</button>`
const { base, close } = await serve((request, response) => response.end({
  '/login': `<title>login</title><form action=/in>${FORM}</form>`, // a new page follows
  '/app': `<title>app</title>${FORM}<script>go.onclick = () => setTimeout(() => document.querySelectorAll('input').forEach(i => i.remove()), 300)</script>`, // the form goes away
  '/refused': `<title>refused</title>${FORM}<script>go.onclick = () => { p.value = '' }</script>`, // the form stays
  '/script': `<title>script</title>${FORM}<script>go.onclick = () => setTimeout(() => { location.href = '/in' }, 200)</script>`, // a script opens the new page
}[request.url.split('?')[0]] ?? `<title>${request.url.split('?')[0]}</title>x`))
const other = base.replace('127.0.0.1', 'other.localhost')
let browser = await launch(`${base}/a`, { port: 9356 })
const { profile } = browser
let ui = browser.ui

const page = async (title, not) => browser.connect(await until(title, async () =>
  (await browser.targets()).find(t => t.title === title && t.id !== not)))
const go = text => ui.run(`address.value = ${JSON.stringify(text)}; $('bar').requestSubmit()`)
const size = page => page.run('Math.round(devicePixelRatio * 100)')
const key = async (page, code, name) => {
  for (const type of ['rawKeyDown', 'keyUp'])
    await page.call('Input.dispatchKeyEvent', { type, key: name, windowsVirtualKeyCode: code, nativeVirtualKeyCode: code, modifiers: 2 })
}
// The engine drops the key while another window is in front, as when tests run side by side.
const zoomTo = (page, wanted, ...sign) => until('zoom ' + wanted, async () => {
  if ((await size(page)) === wanted) return true
  await key(page, ...sign)
  await sleep(300)
})

try {
  let first = await page('/a')
  await sleep(1000)
  const usual = await size(first)
  await go(`${other}/b`)
  const there = await page('/b')
  await sleep(500)
  await zoomTo(there, usual * 1.25, 107, '+') // 110%, then 125%
  const large = await size(there)
  await go(`${base}/a`)
  first = await page('/a')
  await until('the usual size elsewhere', async () => (await size(first)) === usual)
  await go(`${other}/c`)
  await until('large again', async () => (await size(await page('/c'))) === large)
  await ui.run(`$('new').click()`)
  await until('empty tab', () => ui.run(`document.querySelectorAll('.tab').length === 2 && !address.value`))
  await go(`${other}/d`)
  const second = await page('/d')
  await until('large in a new tab', async () => (await size(second)) === large)
  step('zoom belongs to the site, in every tab')

  await browser.stop(true)
  browser = await launch(`${other}/e`, { port: 9356, profile })
  ui = browser.ui
  await until('large after a restart', async () => (await size(await page('/e'))) === large)
  await go(`${other}/g`) // the keys need a focused page, and the first one is not
  const again = await page('/g')
  await until('large on the next page', async () => (await size(again)) === large)
  await sleep(500)
  await zoomTo(again, usual, 109, '-')
  await go(`${other}/f`)
  await sleep(700)
  assert.equal(await size(await page('/f')), usual)
  step('zoom survives a restart and can be taken back')

  const offer = () => ui.run(`$('offer').hidden ? null : $('question').textContent`)
  let count = 0
  const login = async (path, password) => {
    const url = `${base}${path}?${++count}` // so that the last form is not taken for this one
    await go(url)
    const form = await browser.connect(await until(url, async () => (await browser.targets()).find(t => t.url === url)))
    await until('whole form', () => form.run(`location.href === '${url}' && document.readyState === 'complete'`))
    await form.run(`u.value = 'me@x.test'; p.value = ${JSON.stringify(password)}; document.querySelector('#go').click()`)
  }
  await login('/refused', 'wrong')
  await sleep(1300)
  assert.equal(await offer(), null)
  step('a refused login is not offered')

  await login('/login', 'first')
  assert.equal(await until('offer', offer), 'Elmentsem a jelszót? me@x.test – 127.0.0.1')
  if (process.argv[3]) {
    const { data } = await ui.call('Page.captureScreenshot')
    writeFileSync(join(process.argv[3], 'offer.png'), Buffer.from(data, 'base64'))
  }
  await ui.run(`$('later').click()`)
  await until('gone', async () => (await offer()) === null)
  await login('/script', 'first')
  await until('offer', offer)
  await ui.run(`$('later').click()`)
  await until('gone', async () => (await offer()) === null)
  await login('/app', 'first')
  await until('offer', offer)
  await ui.run(`$('keep').click()`)
  await until('gone', async () => (await offer()) === null)
  await login('/app', 'first')
  await sleep(1300)
  assert.equal(await offer(), null)
  step('a login is offered once, whether or not a new page follows')

  await login('/login', 'second')
  assert.match(await until('new password', offer), /^Megváltozott a jelszó/)
  await ui.run(`$('keep').click()`)
  await until('gone', async () => (await offer()) === null)
  await go(`${base}/login`)
  await until('form', async () => (await page('login')).run(`p.value === ''`))
  await ui.run(`send('passwords', { action: 'toggle' })`)
  await until('saved user', () => ui.run(`$('logins').textContent.includes('me@x.test')`))
  await ui.run(`$('logins').querySelector('button').click()`)
  await until('filled', async () => (await page('login')).run(`p.value === 'second'`))
  await ui.run(`send('passwords', { action: 'toggle' })`)
  step('a changed password is updated')

  await login('/login', 'third')
  await until('offer', offer)
  await ui.run(`$('never').click()`)
  await until('gone', async () => (await offer()) === null)
  await login('/login', 'fourth')
  await sleep(1300)
  assert.equal(await offer(), null)
  step('never on this site')

  // Pages can send anything here. Nonsense must do no harm, and nothing is offered twice for it.
  const form = await page('/in')
  for (const said of [{}, { login: 1 }, { login: ['a'] }, { login: ['', ''] }, { login: ['a', 'x'.repeat(3000)] }])
    await form.run(`chrome.webview.postMessage(${JSON.stringify(said)}); 1`)
  await sleep(500)
  assert.equal(await offer(), null)
  step('nonsense from a page is ignored')
} finally {
  await browser.stop()
  close()
}
