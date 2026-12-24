// A private window must not see the normal one's cookies, nor leave anything behind.
// Usage: node tests/private.mjs [path to hellbender.exe]
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { readFileSync, readdirSync, rmSync } from 'node:fs'
import { join } from 'node:path'
import { launch, serve, sleep, step, until } from './driver.mjs'

const SECRET = 'titkosnyom7391'
const { base, hits, close } = await serve((request, response) =>
  response.end(`<title>${request.url}</title><img src=/ad/img><p>${request.url}</p>`))
const browser = await launch(`${base}/normal`, { port: 9343, filters: '/ad/*\n' })
const { ui, targets, connect, profile, pid, stop } = browser

const page = async path => {
  const tab = await connect(await until(`page ${path}`, async () => (await targets()).find(t => t.url === base + path)))
  await until(`${path} loaded`, () => tab.run(`document.title === ${JSON.stringify(path)} && document.readyState === "complete"`))
  return tab
}
const go = (ui, text) => ui.run(`address.value = ${JSON.stringify(text)}; $('bar').requestSubmit()`)
const openPrivate = async () => {
  await ui.run(`window.focusAddress()`)
  await until('command', () => ui.run(`!!document.querySelector('.private_window')`))
  await ui.run(`document.querySelector('.private_window').click()`)
  return until('private window', async () => {
    for (const target of (await targets()).filter(t => t.title === 'Hellbender UI')) {
      const strip = await connect(target)
      if (await strip.run(`document.documentElement.classList.contains('private') && !!document.querySelector('.tab')`)) return strip
      strip.close()
    }
  })
}
const strips = async () => (await targets()).filter(t => t.title === 'Hellbender UI').length

try {
  const normal = await page('/normal')
  await normal.run(`document.cookie = 'who=normal; max-age=9999'; localStorage.who = 'normal'; 1`)

  let secret = await openPrivate()
  await go(secret, `${base}/${SECRET}`)
  let tab = await page(`/${SECRET}`)
  assert.equal(await tab.run(`document.cookie + (localStorage.who ?? '')`), '')
  step('a private window starts without the normal cookies')

  await tab.run(`document.cookie = '${SECRET}=1; max-age=9999'; localStorage.who = '${SECRET}'; 1`)
  assert.ok(!(await normal.run('document.cookie')).includes(SECRET))
  await until('filters', () => secret.run(`$('shield').getAttribute('aria-pressed') === 'true'`))
  await sleep(500)
  const before = hits.filter(url => url === '/ad/img').length
  await go(secret, `${base}/${SECRET}?2`)
  tab = await page(`/${SECRET}?2`)
  await sleep(500)
  assert.equal(hits.filter(url => url === '/ad/img').length, before)
  step('ads are blocked there too')

  await secret.run(`send('toggle_blocking')`)
  await until('blocking off', () => secret.run(`$('shield').getAttribute('aria-pressed') === 'false'`))
  await until('ad loads without the shield', () => hits.filter(url => url === '/ad/img').length > before)
  await ui.run(`address.value = '${SECRET}'; address.dispatchEvent(new Event('input')); 1`)
  await sleep(500)
  assert.equal(await ui.run(`document.querySelectorAll('#found [role=option]').length`), 0)
  step('the normal window does not learn about private pages')

  await secret.run(`document.querySelector('.active .close').click()`).catch(() => {})
  await until('private window closed', async () => (await strips()) === 1)
  await sleep(1000)
  secret = await openPrivate()
  await go(secret, `${base}/again`)
  tab = await page('/again')
  assert.equal(await tab.run(`document.cookie + (localStorage.who ?? '')`), '')
  step('cookies are gone after closing it, while the normal window stays open')
  assert.equal(await normal.run('document.cookie'), 'who=normal')

  // Ours, with the private window. It reports an error if a part has just exited by itself.
  try { execFileSync('taskkill', ['/T', '/F', '/PID', pid], { stdio: 'ignore' }) } catch {}
  await until('everything closed', () => targets().then(() => false, () => true))
  await stop(true)
  const filesWith = word => readdirSync(profile, { recursive: true, withFileTypes: true })
    .filter(entry => entry.isFile())
    .map(entry => join(entry.parentPath, entry.name))
    .filter(file => [word, Buffer.from(word, 'utf16le')].some(text => readFileSync(file).includes(text)))
  assert.notEqual(filesWith(`${base}/normal`).length, 0) // the search itself works
  assert.deepEqual(filesWith(SECRET), [])
  step('no file of the profile mentions the private page')
} finally {
  try { execFileSync('taskkill', ['/T', '/F', '/PID', pid], { stdio: 'ignore' }) } catch {} // already gone
  await stop()
  close()
}
