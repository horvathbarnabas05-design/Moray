// The list of saved passwords in the settings, and the offer to fill them in on a login page.
// Usage: node tests/passwords.mjs [path to moray.exe] [screenshot folder]
import assert from 'node:assert/strict'
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { answer, giveFile, launch, serve, sleep, step, until } from './driver.mjs'

const { base, close } = await serve((request, response) => response.end({
  '/login': '<title>login</title><form><input id=u type=email><input id=p type=password></form>',
  '/steps': '<title>steps</title><input id=u type=email name=identifier>', // the password comes on the next page
  '/late': '<title>late</title><script>setTimeout(() => document.body.innerHTML = "<input id=u name=user><input id=p type=password>", 300)</script>x',
  '/register': '<title>register</title><input id=p type=password autocomplete=new-password>',
  '/framed': `<title>framed</title><iframe src="${base}/login" width=400 height=200></iframe>`,
  // Without an origin of its own, a frame could be anybody's text on that site.
  '/boxed': `<title>boxed</title><iframe sandbox=allow-scripts src="${base}/forger"></iframe>`,
  '/forger': `<title>forger</title><input id=u type=email><input id=p type=password><script>
    for (const key of [undefined, '', 'KEY']) chrome.webview.postMessage({ form: true, key }); p.focus()</script>`,
  '/news': '<title>news</title><input id=u type=email name=email>',
}[request.url] ?? `<title>${request.url.slice(1)}</title>x`))
const other = base.replace('127.0.0.1', 'other.localhost')
const folder = mkdtempSync(join(tmpdir(), 'moray-csv-'))
const csv = join(folder, 'in.csv')
writeFileSync(csv, `name,url,username,password,note
a,${base}/x,anna,titok-egy,
a,${base}/y,bela,"titok ""<b>kettő",
b,https://bolt.test/,anna,titok-három,
c,android://kulcs@com.app/,cili,titok-négy,
`)

const browser = await launch(`${base}/start`, { port: 9471 })
try {
  const { ui, pid } = browser
  const shoot = async name => process.argv[3] &&
    writeFileSync(join(process.argv[3], `${name}.png`), Buffer.from((await ui.call('Page.captureScreenshot')).data, 'base64'))
  const page = async title => browser.connect(await until(title, async () => (await browser.targets()).find(t => t.title === title)))
  const visit = async (path, site = base) => {
    await ui.run(`address.value = '${site}/${path}'; $('bar').requestSubmit()`)
    const found = await page(path)
    await until('whole page', () => found.run(`document.readyState === 'complete' && location.pathname === '/${path}'`))
    return found
  }
  const rows = () => ui.run(`[...document.querySelectorAll('.login')].filter(row => !row.hidden).map(row => row.firstChild.innerText.replace('\\n', ' ')).join('|')`)
  const secrets = () => ui.run(`[...document.querySelectorAll('.login input')].map(i => i.value).join('|')`)
  const button = (nth, name) => ui.run(`document.querySelectorAll('.login')[${nth}].querySelector('.${name}').click()`)
  const bar = () => ui.run(`$('passwords').hidden ? null : [...$('logins').children].map(b => b.textContent).join()`)
  const quiet = async why => { await sleep(700); assert.equal(await bar(), null, why) }
  const host = base.slice('http://'.length)

  await visit('login')
  await quiet('nothing is saved yet')
  await visit('start')
  await ui.run(`send('toggle_settings')`)
  await until('open', () => ui.run(`!$('settings').hidden`))
  await ui.run(`$('topics').querySelector('[data-topic=topic-passwords]').click()`)
  await until('empty', () => ui.run(`$('saved-count').textContent === 'Még nincs egy sem.'`))
  await ui.run(`$('import-passwords').click()`)
  await giveFile([pid], csv)
  const ALL = `bolt.test anna|com.app (Android-alkalmazás) cili|http://${host} anna|http://${host} bela`
  await until('all', async () => (await rows()) === ALL)
  assert.ok(!(await ui.run(`document.documentElement.outerHTML`)).includes('titok'))
  await button(3, 'show')
  await until('shown', async () => (await secrets()) === 'titok "<b>kettő')
  await shoot('passwords')
  await ui.run(`$('find-login').value = 'BOLT'; $('find-login').oninput()`)
  assert.equal(await rows(), 'bolt.test anna')
  await ui.run(`$('find-login').value = ''; $('find-login').oninput()`)
  step('imported logins are listed, and a password shows when asked for')

  await button(3, 'show')
  assert.equal(await secrets(), '')
  await button(0, 'show')
  await until('shown', async () => (await secrets()) === 'titok-három')
  await ui.run(`$('topics').firstChild.click()`)
  assert.equal(await secrets() + await rows(), '')
  await ui.run(`$('topics').querySelector('[data-topic=topic-passwords]').click()`)
  await until('back', async () => (await rows()) === ALL)
  assert.equal(await secrets(), '')
  await button(0, 'remove')
  assert.match(await answer(pid), /bolt\.test/)
  await until('deleted', async () => (await rows()) === ALL.slice(ALL.indexOf('|') + 1))
  await button(0, 'show')
  await until('shown', async () => (await secrets()) === 'titok-négy')
  await ui.run(`send('toggle_settings')`)
  await until('closed', () => ui.run(`$('settings').hidden`))
  assert.equal(await secrets() + await rows(), '')
  step('a password is gone when the list is left, and a login can be deleted')

  const login = await visit('login')
  await until('offered', async () => (await bar()) === 'anna,bela')
  assert.ok(await ui.run(`!$('suggestion').hidden && $('save').hidden`))
  assert.equal(await login.run('u.value + p.value'), '')
  await shoot('suggestion')
  await ui.run(`[...document.querySelectorAll('#logins button')].find(b => b.textContent === 'bela').click()`)
  await until('filled', () => login.run(`u.value === 'bela' && p.value === 'titok "<b>kettő'`))
  await until('done', async () => (await bar()) === null)
  step('a login page is offered what is saved for it, and filled only on a click')

  await visit('steps')
  await quiet('the field has no focus yet')
  await (await page('steps')).run(`u.focus()`)
  await until('name only', async () => (await bar()) === 'anna,bela')
  await ui.run(`$('passwords').querySelector('.shut').click()`)
  await until('closed', async () => (await bar()) === null)
  await (await page('steps')).run(`u.blur(); u.focus()`)
  await quiet('closed by the user')
  const late = await visit('late')
  await until('fields', () => late.run(`!!document.querySelector('#p')`))
  await late.run(`p.focus()`)
  await until('late form', async () => (await bar()) === 'anna,bela')
  await ui.run(`$('new').click()`)
  await until('another tab', async () => (await bar()) === null)
  step('it works for a form in steps or a late one, and leaves with the page')

  for (const [path, site, field] of [['register', base, 'p'], ['news', base, 'u'], ['login', other, 'p'], ['start', base]]) {
    const found = await visit(path, site)
    if (field) await found.run(`${field}.focus()`)
    await quiet(path + ' on ' + site)
  }
  step('other forms and other sites are left alone')

  const inside = async path => browser.connect(await until('frame ' + path, async () =>
    (await (await fetch('http://127.0.0.1:9471/json')).json()).find(t => t.type === 'iframe' && t.url === base + path)))
  await visit('boxed', other)
  assert.equal(await (await inside('/forger')).run(`origin + location.origin + typeof chrome.webview`), 'null' + base + 'object')
  await quiet('a frame without an origin')
  const outer = await visit('framed', other)
  await until('offered', async () => (await bar()) === 'anna,bela')
  assert.equal(await ui.run(`$('suggestion').textContent`), 'Belépés mentett adatokkal (127.0.0.1):')
  await shoot('frame')
  const form = await inside('/login')
  assert.equal(await form.run('u.value + p.value'), '')
  await ui.run(`[...document.querySelectorAll('#logins button')].find(b => b.textContent === 'anna').click()`)
  await until('filled', () => form.run(`u.value === 'anna' && p.value === 'titok-egy'`))
  await until('done', async () => (await bar()) === null)
  step('a form in a frame is offered what is saved for the site of the frame, and no other')

  // What is sent there belongs to the site of the frame, too. An ad pressing its own button is not asked about.
  await form.run(`document.body.innerHTML = '<input id=u name=user value=dora><input id=p type=password value=uj-titok><button style="position:fixed;left:0;top:100px;width:200px;height:50px" onclick="setTimeout(() => p.remove(), 100)">ok</button>'`)
  const press = type => outer.call('Input.dispatchMouseEvent', { type, x: 60, y: 135, button: 'left', clickCount: 1 })
  await form.run(`{ const old = document.querySelector('button').onclick; document.querySelector('button').onclick = null; document.querySelector('button').click(); document.querySelector('button').onclick = old }`)
  await sleep(700)
  assert.equal(await ui.run(`$('offer').hidden`), true)
  await press('mousePressed'); await press('mouseReleased')
  await until('save?', () => ui.run(`!$('offer').hidden`))
  assert.equal(await ui.run(`$('question').textContent`), 'Elmentsem a jelszót? dora – 127.0.0.1')
  step('a login used in a frame can be saved, after a real click only')
} finally {
  await browser.stop()
  close()
  rmSync(folder, { recursive: true, force: true })
}
