// The settings list what sites may use, and take it back.
// Usage: node tests/permissions.mjs [path to moray.exe] [folder for pictures]
import assert from 'node:assert/strict'
import { mkdirSync, mkdtempSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { launch, serve, step, until } from './driver.mjs'

const { base, close } = await serve((request, response) => response.end('<title>Page</title>'))
// The answers of the user as the engine keeps them.
const profile = mkdtempSync(join(tmpdir(), 'moray-test-')), folder = join(profile, 'EBWebView', 'Default')
mkdirSync(folder, { recursive: true })
writeFileSync(join(folder, 'Preferences'), JSON.stringify({ profile: { content_settings: { exceptions: {
  notifications: { [`${base},*`]: { setting: 1 } },
  geolocation: { 'https://news.example:443,*': { setting: 2 } },
} } } }))
const browser = await launch(`${base}/`, { port: 9498, profile })
const { ui } = browser
try {
  const page = await browser.connect(await until('page', async () => (await browser.targets()).find(target => target.url === `${base}/`)))
  const state = () => page.run(`navigator.permissions.query({ name: 'notifications' }).then(({ state }) => state)`)
  const rows = () => ui.run(`[...$('permissions').children].map(row => row.firstChild.textContent).join('|')`)
  await until('strip', () => ui.run(`!!document.querySelector('.tab')`))
  await until('the page itself', () => page.run(`location.origin === '${base}'`)) // until then it is an empty one
  assert.equal(await state(), 'granted')
  await ui.run(`send('toggle_settings')`)
  await until('list', async () => (await rows()).split('|').length === 2)
  assert.match(await rows(), /127\.0\.0\.1:\d+Értesítések: engedélyezve/)
  assert.match(await rows(), /news\.exampleHelyadatok: tiltva/)
  await ui.run(`$('topics').querySelector('[data-topic=topic-privacy]').click()`)
  if (process.argv[3]) writeFileSync(join(process.argv[3], 'permissions.png'), Buffer.from((await ui.call('Page.captureScreenshot')).data, 'base64'))
  step('the list tells what each site may use')

  await ui.run(`[...$('permissions').children].find(row => row.textContent.includes('127')).querySelector('button').click()`)
  await until('one row', async () => (await rows()).split('|').length === 1)
  assert.equal(await state(), 'prompt')
  await ui.run(`$('permissions').querySelector('button').click()`)
  await until('no row', async () => await rows() === '')
  assert.match(await ui.run(`$('no-permissions').textContent`), /Még egy webhely sem/)
  step('taken back, the site has to ask again')
} finally {
  await browser.stop()
  close()
}
