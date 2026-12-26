// Extensions: added from a file, updated, switched off, kept after a restart, removed; and what they must not reach.
// Usage: node tests/extensions.mjs [path to moray.exe] [folder for pictures]
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { answer, giveFile, launch, serve, sleep, step, until } from './driver.mjs'

const work = mkdtempSync(join(tmpdir(), 'moray-extension-'))
// Packs an extension as a .crx: a .zip with something in front. Like many, it lies in a folder of its own.
const pack = (file, manifest, files = {}) => {
  const folder = join(work, file)
  mkdirSync(join(folder, 'dist', '_metadata'), { recursive: true })
  mkdirSync(join(folder, 'dist', '_locales', 'en'), { recursive: true })
  const all = { '_locales/en/messages.json': '{"appName":{"message":"Trial extension"}}', '_metadata/x.json': '{}', ...files,
    'manifest.json': JSON.stringify({ manifest_version: 3, name: '__MSG_appName__', default_locale: 'en', version: '1.0', ...manifest }) }
  for (const [name, text] of Object.entries(all)) writeFileSync(join(folder, 'dist', name), text)
  execFileSync('C:/Windows/System32/tar.exe', ['-a', '-cf', folder + '.zip', '-C', folder, 'dist'])
  writeFileSync(folder + '.crx', Buffer.concat([Buffer.from('Cr24\x03\0\0\0\x05\0\0\0.....', 'latin1'), readFileSync(folder + '.zip')]))
  return folder + '.crx'
}
const working = {
  permissions: ['storage', 'tabs', 'scripting'], host_permissions: ['<all_urls>'], options_ui: { page: 'options.html', open_in_tab: true },
  content_scripts: [{ matches: ['<all_urls>'], js: ['content.js'], match_about_blank: true, match_origin_as_fallback: true, all_frames: true }],
}
const files = {
  'content.js': `document.documentElement.dataset.trial = chrome.runtime.getManifest().version`,
  'options.html': '<title>Trial options</title><script src="options.js"></script>',
  'options.js': `window.look = async () => {
    const out = {}
    for (const tab of await chrome.tabs.query({})) out[tab.id + ' ' + tab.title] = await chrome.scripting.executeScript({ target: { tabId: tab.id }, func: () => location.href }).then(([{ result }]) => result, () => 'refused')
    return Object.values(out)
  }`,
}
const first = pack('first', working, files), second = pack('second', { ...working, version: '2.0' }, files)
const greedy = pack('greedy', { name: 'Greedy', optional_permissions: ['debugger'] })
writeFileSync(join(work, 'broken.zip'), 'not a package')

const { base, close } = await serve((request, response) => response.end('<title>Page</title>'))
let browser = await launch(`${base}/`, { port: 9491 })
try {
  let { ui, pid, profile } = browser
  const list = () => ui.run(`[...document.querySelectorAll('#extensions .row > span')].map(name => name.innerText).join()`)
  const settings = async () => {
    await ui.run(`send('toggle_settings')`)
    await until('settings', () => ui.run(`!$('settings').hidden`))
    await ui.run(`[...$('topics').children].find(topic => topic.textContent === 'Bővítmények').click()`)
  }
  // Presses the button, gives the file, and returns what the program says to it.
  const add = async file => {
    await ui.run(`$('add-extension').click()`)
    await giveFile(pid, file)
    return answer(pid)
  }
  const trial = async () => {
    const target = await until('page', async () => (await browser.targets()).find(target => target.url === `${base}/`))
    const page = await browser.connect(target)
    await until('loaded', () => page.run(`document.title === 'Page' && document.readyState === 'complete'`))
    await page.call('Page.reload')
    await sleep(700)
    await until('loaded again', () => page.run(`document.title === 'Page' && document.readyState === 'complete'`))
    const found = await page.run('document.documentElement.dataset.trial')
    page.close()
    return found
  }
  assert.equal(await trial(), undefined)
  await settings()
  assert.match(await add(join(work, 'broken.zip')), /nem bővítmény/)
  assert.match(await add(greedy), /debugger/)
  assert.equal(await list(), '')
  assert.deepEqual(readdirSync(join(profile, 'extensions')), [])
  step('a file that is no extension is refused, and so is one that could reach the passwords')

  assert.match(await add(first), /Trial extension 1\.0\s+Minden oldalt láthat/)
  await until('listed', async () => (await list()).startsWith('Trial extension'))
  if (process.argv[3]) writeFileSync(join(process.argv[3], 'extensions.png'), Buffer.from((await ui.call('Page.captureScreenshot')).data, 'base64'))
  assert.equal(await trial(), '1.0')
  step('an extension is added from a .crx and works in the pages')

  await ui.run(`[...document.querySelectorAll('#extensions button')].find(button => button.textContent === 'Beállításai').click()`)
  const options = await browser.connect(await until('options', async () => (await browser.targets()).find(target => target.title === 'Trial options')))
  await until('its page', () => options.run('typeof chrome.storage === "object"'))
  await options.run(`chrome.storage.local.set({ kept: 'yes' })`)
  await until('its script', () => options.run('typeof look === "function"'))
  const reached = await options.run('look()')
  assert.ok(reached.includes(`${base}/`) && reached.includes('refused'), String(reached))
  assert.equal(reached.filter(url => !url.startsWith('http') && url !== 'refused').length, 0, String(reached))
  assert.equal(await ui.run('document.documentElement.dataset.trial'), undefined)
  step('it reaches the pages, but not the interface of the browser')

  await settings()
  await add(second)
  await until('updated', async () => (await list()).includes('2.0'))
  assert.equal(await trial(), '2.0')
  await ui.run(`document.querySelector('#extensions input').click()`)
  await until('off', () => ui.run(`!document.querySelector('#extensions input').checked && ![...document.querySelectorAll('#extensions button')].some(button => button.textContent === 'Beállításai')`))
  assert.equal(await trial(), undefined)
  await ui.run(`document.querySelector('#extensions input').click()`)
  await until('on', () => ui.run(`[...document.querySelectorAll('#extensions button')].some(button => button.textContent === 'Beállításai')`))
  step('a new version takes the place of the old one, and it can be switched off')

  await browser.stop(true)
  await sleep(500)
  browser = await launch(`${base}/`, { port: 9491, profile })
  ;({ ui, pid } = browser)
  await until('strip', () => ui.run(`document.querySelectorAll('.tab').length > 0`))
  assert.equal(await trial(), '2.0')
  await settings()
  await until('listed', async () => (await list()).startsWith('Trial extension'))
  await ui.run(`[...document.querySelectorAll('#extensions button')].find(button => button.textContent === 'Beállításai').click()`)
  const again = await browser.connect(await until('options', async () => (await browser.targets()).filter(target => target.title === 'Trial options').at(-1)))
  await until('its page', () => again.run('typeof chrome.storage === "object"'))
  assert.deepEqual(await again.run(`chrome.storage.local.get()`), { kept: 'yes' })
  step('it stays after a restart, with what it had stored')

  await settings()
  await until('listed', async () => (await list()).startsWith('Trial extension'))
  await ui.run(`document.querySelector('#extensions .shut').click()`)
  assert.match(await answer(pid), /Trial extension/)
  await until('gone', async () => await list() === '')
  assert.deepEqual(readdirSync(join(profile, 'extensions')), ['index.json'])
  assert.equal(await trial(), undefined)
  step('removed, nothing of it stays')
} finally {
  await browser.stop()
  close()
  rmSync(work, { recursive: true, force: true })
}
