// Links opened by other programs become tabs of the running window.
// Usage: node tests/links.mjs [path to hellbender.exe]
import assert from 'node:assert/strict'
import { spawn } from 'node:child_process'
import { writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { launch, serve, sleep, step, until } from './driver.mjs'

const exe = process.argv[2] ?? 'target/debug/hellbender.exe'
const { base, close } = await serve((request, response) => response.end(`<title>${request.url}</title>`))
const browser = await launch(`${base}/first`, { port: 9345 })
const { ui, targets, profile } = browser
const titles = () => ui.run(`[...document.querySelectorAll('.name')].map(n => n.textContent).sort().join()`)
// Resolves with the exit code, or fails if it became a browser of its own.
const open = link => new Promise((done, fail) => {
  const child = spawn(exe, [link], { env: { ...process.env, HELLBENDER_DATA: profile,
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: '--remote-debugging-port=9345' } })
  const timer = setTimeout(() => { child.kill(); fail(new Error('a second window opened for ' + link)) }, 8000)
  child.once('exit', code => { clearTimeout(timer); done(code) })
})

try {
  await until('first', async () => (await titles()) === '/first')
  assert.equal(await open(`${base}/link?a=1&b="x y"`), 0)
  await until('link', async () => (await titles()).includes('/link?a=1&b='))
  step('a link opens in the running window')

  const many = Array.from({ length: 12 }, (_, i) => `/many${i}`)
  assert.deepEqual(await Promise.all(many.map(path => open(base + path))), many.map(() => 0))
  await until('all', async () => { const all = await titles(); return many.every(path => all.split(',').includes(path)) })
  assert.equal((await titles()).split(',').length, 14)
  step('twelve at once all arrive, each one time')

  const file = join(profile, 'saját oldal.html')
  writeFileSync(file, '<meta charset=utf-8><title>fájl</title>')
  assert.equal(await open(file), 0)
  await until('file', async () => (await titles()).includes('fájl'))
  step('a local file opens too')

  await sleep(300)
  assert.equal((await targets()).filter(t => t.title === 'Hellbender UI').length, 1)
} finally {
  await browser.stop()
  close()
}
