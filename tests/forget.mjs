// A site that its own stored data keeps empty opens again once that is deleted; other sites keep theirs.
// Usage: node tests/forget.mjs [path to moray.exe]
import assert from 'node:assert/strict'
import { answer, launch, serve, step, until } from './driver.mjs'

const sent = {} // the cookies of the last visit, by address
let giving = true // a page that starts anew gets no new ones
const { base, close } = await serve((request, response) => {
  const host = request.headers.host.split(':')[0]
  if (request.url === '/worker.js') return response.setHeader('content-type', 'text/javascript').end(`
    onactivate = event => event.waitUntil(clients.claim())
    onfetch = event => event.request.mode === 'navigate' && event.respondWith(new Response('<title>empty</title>', { headers: { 'content-type': 'text/html' } }))`)
  sent[host + request.url] = request.headers.cookie ?? ''
  if (request.url === '/set' && giving) response.setHeader('set-cookie', ['own=1; Max-Age=999', `wide=1; Max-Age=999; Domain=${host.split('.').slice(-2).join('.')}`])
  // The page writes once more when it goes, as real ones do.
  response.setHeader('content-type', 'text/html').end(`<title>${host}${request.url}</title><script>
    addEventListener('pagehide', () => localStorage.late = 1)
    if (location.pathname === '/set') { localStorage.kept = 1; indexedDB.open('base') }
    if (location.search === '?broken') navigator.serviceWorker.register('/worker.js').then(() => navigator.serviceWorker.ready).then(() => document.title = 'broken')</script>`)
})
const { port } = new URL(base), site = `http://www.shop.localhost:${port}`, part = `http://m.shop.localhost:${port}`, other = `http://other.localhost:${port}`
const browser = await launch(`${other}/set`, { port: 9391 })
const { ui, pid, targets, connect } = browser
const page = title => until(title, async () => { const target = (await targets()).find(t => t.title === title); return target && connect(target) })
const open = (address, title) => ui.run(`send('open_tab', { url: '${address}' })`).then(() => page(title))
const stored = `(async () => JSON.stringify([document.cookie.split('; ').sort().join(), Object.keys(localStorage).sort().join(), (await indexedDB.databases()).length, (await navigator.serviceWorker.getRegistrations()).length]))()`
try {
  await page('other.localhost/set')
  await open(`${part}/set`, 'm.shop.localhost/set')
  // This tab gets a window of its own.
  const [x, y] = await ui.run(`(() => { const box = document.querySelectorAll('.tab')[1].getBoundingClientRect(); return [box.x + box.width / 2, box.y + box.height / 2] })()`)
  for (const [type, dx, dy] of [['mousePressed', 0, 0], ['mouseMoved', 2, 12], ['mouseMoved', 80, 300], ['mouseReleased', 80, 300]])
    await ui.call('Input.dispatchMouseEvent', { type, x: x + dx, y: y + dy, button: 'left', buttons: type === 'mouseReleased' ? 0 : 1, clickCount: 1 })
  await until('second window', async () => (await targets()).filter(t => t.title === 'Moray UI').length === 2)
  await open(`${site}/set`, 'www.shop.localhost/set')
  await ui.run(`go('${site}/?broken')`)
  await page('broken')
  await ui.run(`go('${site}/')`)
  await page('empty')
  step('its own stored data keeps the site empty')

  await ui.run(`send('toggle_settings')`)
  await until('button', () => ui.run(`!$('settings').hidden && !$('forget-site').disabled`))
  giving = false
  delete sent['m.shop.localhost/set']
  await ui.run(`$('forget-site').click()`)
  assert.match(await answer(pid), /www\.shop\.localhost/)
  const again = await page('www.shop.localhost/')
  assert.equal(sent['www.shop.localhost/'], '')
  assert.equal(await again.run(stored), '["","",0,0]')
  assert.equal(await ui.run(`$('settings').hidden`), true)
  step('without it the site opens, and has nothing left')

  await until('its visit', () => sent['m.shop.localhost/set'] !== undefined)
  assert.equal(sent['m.shop.localhost/set'], '')
  step('its page in another window starts anew too')
  const kept = await page('other.localhost/set')
  assert.equal(await kept.run(stored), '["own=1,wide=1","kept",1,0]')
  step('another site keeps its cookies and data')

  await ui.run(`send('new_tab')`)
  await until('start page', () => ui.run(`document.querySelectorAll('.tab').length === 3`))
  await ui.run(`send('toggle_settings')`)
  await until('settings', () => ui.run(`!$('settings').hidden`))
  assert.equal(await ui.run(`$('forget-site').disabled`), true)
  step('there is nothing to delete on the start page')
} finally {
  await browser.stop()
  close()
}
