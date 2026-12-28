// Other sites get no cookies, and links lose the codes that tell where a visitor came from.
// Usage: node tests/privacy.mjs [path to moray.exe]
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { launch, serve, sleep, step, until } from './driver.mjs'

const embedded = { cookies: {}, forms: [], signals: {} } // what the server saw
const { base, close } = await serve((request, response) => {
  const { url, headers, method } = request
  embedded.signals[url] = headers['sec-gpc'] ?? ''
  const cookie = 'SameSite=None; Secure; Path=/'
  if (url === '/set') response.setHeader('set-cookie', `third=1; ${cookie}`)
  if (url.startsWith('/in-')) {
    embedded.cookies[url] = headers.cookie ?? ''
    response.setHeader('set-cookie', `seen=1; ${cookie}`)
    return response.end()
  }
  if (url === '/own') {
    embedded.own = headers.cookie ?? ''
    response.setHeader('set-cookie', 'mine=1; Path=/')
    return response.end()
  }
  if (url === '/embed') {
    return response.end(`<title>/embed</title><img src=/own><img src="${third}/in-image"><iframe src="${third}/in-frame"></iframe>
      <script>fetch("${third}/in-fetch", { mode: 'no-cors', credentials: 'include' })</script>`)
  }
  if (url === '/away') return response.writeHead(302, { location: '/landed?utm_source=x&id=2' }).end()
  if (method === 'POST') {
    let body = ''
    return request.on('data', part => body += part).on('end', () => {
      embedded.forms.push(`${url} ${body}`)
      response.end(`<title>${url}</title>`)
    })
  }
  response.end(`<title>${url}</title><form method=post action="/form?utm_source=x"><input name=a value=1></form>
    <a href="/link?id=1&utm_source=x&fbclid=y#part">link</a>`)
})
const port = new URL(base).port
const first = `http://first.localhost:${port}`, third = `http://third.localhost:${port}`

let browser = await launch(`${first}/start`, { port: 9357 })
const page = title => until(title, async () => {
  const target = (await browser.targets()).find(target => target.type === 'page' && target.title.replaceAll('&amp;', '&') === title)
  return target && browser.connect(target)
})
const go = async address => {
  await browser.ui.run(`address.value = '${address}'; $('bar').requestSubmit()`)
  return page(new URL(address).pathname)
}
// Twice, because the first visit is what would leave the cookies.
const embed = async () => {
  await go(`${third}/set`)
  for (let i = 0; i < 2; i++) {
    embedded.cookies = {}
    await go(`${first}/other`)
    await go(`${first}/embed`)
    await until('all three', () => Object.keys(embedded.cookies).length === 3)
  }
  return Object.values(embedded.cookies)
}
const restart = async () => {
  const { profile, pid, exited } = browser
  process.kill(pid) // and at once again, while the old engine still writes its settings
  await exited
  browser = await launch(`${first}/start`, { port: 9357, profile })
  await page('/start')
}
const none = ['', '', '']

try {
  let tab = await page('/start')
  assert.deepEqual(await embed(), none)
  assert.equal(embedded.own, 'mine=1')
  step('a site gets its own cookies, those embedded in it get none')

  const asks = async () => (await page('/embed')).run('String(navigator.globalPrivacyControl)')
  const told = () => ['/embed', '/own', '/in-image', '/in-frame', '/in-fetch'].map(url => embedded.signals[url]).join()
  assert.deepEqual([told(), await asks()], ['1,1,1,1,1', 'true'])
  await browser.ui.run(`send('toggle_settings')`)
  await until('settings', () => browser.ui.run(`!$('settings').hidden && $('no_sale').checked`))
  await browser.ui.run(`$('no_sale').click()`)
  await until('saved', () => JSON.parse(readFileSync(join(browser.profile, 'settings.json'))).no_sale === false)
  await browser.ui.run(`send('new_tab')`)
  await until('new tab', () => browser.ui.run(`document.querySelectorAll('.tab').length === 2 && !address.value`))
  await go(`${first}/fresh`)
  await browser.ui.run(`send('close', { id: Number(document.querySelector('.tab').dataset.id) })`)
  await go(`${first}/embed`)
  await until('all again', () => told() === ',,,,')
  assert.equal(await asks(), 'undefined')
  step('every site is told not to sell the data, until the user switches it off')

  await go(`${first}/other`)
  tab = await page('/other')
  await tab.run(`document.querySelector('a').click()`)
  tab = await page('/link?id=1')
  assert.equal(await tab.run('location.href'), `${first}/link?id=1#part`)
  await tab.run('history.back()')
  tab = await page('/other')
  await until('form', () => tab.run(`document.forms.length > 0`))
  await tab.run(`document.forms[0].submit()`)
  await page('/form?utm_source=x')
  assert.deepEqual(embedded.forms, ['/form?utm_source=x a=1'])
  step('a link loses its tracking codes and nothing else, a sent form is left alone')

  await go(`${first}/other`)
  await browser.ui.run(`send('toggle_blocking')`)
  await until('shield off', () => browser.ui.run(`$('shield').getAttribute('aria-pressed') === 'false'`))
  await sleep(700) // the page loads again
  tab = await page('/other')
  await tab.run(`document.querySelector('a').click()`)
  await page('/link?id=1&utm_source=x&fbclid=y')
  await restart()
  assert.match((await embed()).join(' | '), /third=1.*\|.*third=1.*\|.*third=1/)
  step('the shield switches both off for one site, the cookies from the next start')

  await browser.ui.run(`send('toggle_blocking')`)
  await until('shield on', () => browser.ui.run(`$('shield').getAttribute('aria-pressed') === 'true'`))
  await restart()
  assert.deepEqual(await embed(), none)
  await browser.ui.run(`send('toggle_settings')`)
  await until('settings', () => browser.ui.run(`!$('settings').hidden && $('block_cookies').checked`))
  await browser.ui.run(`$('block_cookies').checked = false; $('block_cookies').dispatchEvent(new Event('change', { bubbles: true }))`)
  await until('saved', () => JSON.parse(readFileSync(join(browser.profile, 'settings.json'))).block_cookies === false)
  await restart()
  assert.match((await embed()).join(' | '), /third=1.*\|.*third=1.*\|.*third=1/)
  step('back on, and off everywhere in the settings')
} finally {
  await browser.stop()
  close()
}
