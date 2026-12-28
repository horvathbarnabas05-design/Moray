// Downloads and uploads: node tests/downloads.mjs [exe] [folder for a screenshot]
// Everything is saved into the test profile, never into the user's own folder.
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { answer, giveFile, launch, serve, sleep, step, until } from './driver.mjs'

const CHUNK = 65536, CHUNKS = 60
const { base, close } = await serve((request, response) => {
  const name = request.url.slice(1)
  if (!name.includes('.')) return response.end(`<title>${name}</title>
    <a id=small href=/small.txt>a</a> <a id=slow href=/slow-${name}.bin>b</a> <a id=blank target=_blank href=/blank.txt>c</a>
    <a id=long href=/${'x'.repeat(150)}%3Cb%3E.txt>d</a>
    <input id=file type=file style="position:fixed;left:0;top:100px;width:80px;height:60px">`)
  response.setHeader('content-disposition', `attachment; filename="${name}"`)
  response.setHeader('content-type', 'application/octet-stream')
  if (!name.startsWith('slow')) return response.end('hello')
  response.setHeader('content-length', CHUNKS * CHUNK)
  let sent = 0
  const timer = setInterval(() => { response.write(Buffer.alloc(CHUNK)); if (++sent === CHUNKS) { clearInterval(timer); response.end() } }, 150)
  response.on('close', () => clearInterval(timer))
})
const profile = mkdtempSync(join(tmpdir(), 'moray-test-')), folder = join(profile, 'Files')
mkdirSync(folder)
mkdirSync(join(profile, 'EBWebView/Default'), { recursive: true })
writeFileSync(join(profile, 'EBWebView/Default/Preferences'), JSON.stringify({ download: { default_directory: folder, directory_upgrade: true } }))
const browser = await launch(base + '/one', { port: 9465, profile })
const { ui, pid, connect, targets, exited, stop } = browser
const page = async title => connect(await until(title, async () => (await targets()).find(t => t.title === title)))
// With the mouse: when a script starts a second download, the engine asks the user first.
const click = async (page, id) => {
  const at = await page.run(`(({ x, y, width, height }) => ({ x: x + width / 2, y: y + height / 2 }))(document.getElementById('${id}').getBoundingClientRect())`)
  for (const type of ['mousePressed', 'mouseReleased']) await page.call('Input.dispatchMouseEvent', { type, ...at, button: 'left', clickCount: 1 })
}
let one
const open = name => one.call('Runtime.evaluate', { expression: `window.open('/${name}')`, userGesture: true })
const files = () => ui.run('files')
const newest = async (name, state) => until(`${name} ${state}`, async () => {
  const [file] = await files()
  if (file?.name !== name || file.state !== state) throw new Error(JSON.stringify(file))
  return file
})
const press = label => ui.run(`document.querySelector('#files > div:nth-child(2) [aria-label="${label}"]').click()`)
const tabs = () => ui.run(`document.querySelectorAll('.tab').length`)
const button = () => ui.run(`$('download').hidden ? null : $('download').textContent.trim()`)
try {
  one = await page('one')
  assert.equal(await button(), null)
  await click(one, 'small')
  await newest('small.txt', 'done')
  assert.equal(readFileSync(join(folder, 'small.txt'), 'utf8'), 'hello')
  assert.equal(await button(), '')
  assert.ok(await ui.run(`$('download').classList.contains('fresh')`))
  await ui.run(`$('download').click()`)
  await until('list', () => ui.run(`!$('files').hidden && $('files').children.length === 2`))
  assert.ok(!await ui.run(`$('download').classList.contains('fresh')`))
  step('a file arrives, and the button and the list show it')

  await click(one, 'slow')
  await newest('slow-one.bin', 'running')
  await until('share', async () => /^\d+%$/.test(await button()))
  await until('it grows', async () => (await files())[0].received > 0)
  if (process.argv[3]) writeFileSync(join(process.argv[3], 'files.png'), Buffer.from((await ui.call('Page.captureScreenshot')).data, 'base64'))
  await press('Szünet')
  await newest('slow-one.bin', 'paused')
  await press('Folytatás')
  await newest('slow-one.bin', 'running')
  await press('Leállítás')
  assert.equal((await newest('slow-one.bin', 'failed')).reason, 'leállítva')
  await until('the rest of it is gone', () => !existsSync(join(folder, 'slow-one.bin'))) // the engine deletes it a moment later
  step('pause, go on, stop')

  await open('two')
  const two = await page('two')
  await click(two, 'slow')
  await newest('slow-two.bin', 'running')
  const count = await tabs()
  await ui.run(`send('close', { id: active })`)
  await until('closed', async () => await tabs() === count - 1)
  const { received } = (await files())[0]
  await until('it goes on', async () => (await files())[0].received > received)
  await newest('slow-two.bin', 'done')
  assert.equal(readFileSync(join(folder, 'slow-two.bin')).length, CHUNKS * CHUNK)
  step('a download goes on when its tab is closed')

  await open('three')
  const three = await page('three'), before = await tabs()
  await click(three, 'blank')
  await newest('blank.txt', 'done')
  await until('no empty tab', async () => await tabs() === before)
  await until('back on the page', () => ui.run(`document.querySelector('.active .name').textContent === 'three'`))
  step('a link that opens a tab only for a file leaves no empty tab')

  await ui.run(`$('files').querySelector('[data-key=clear]').click()`)
  await until('empty', async () => !(await files()).length && await button() === null)
  assert.ok(existsSync(join(folder, 'small.txt')))
  step('clearing the list keeps the files')

  await ui.run(`send('toggle_settings')`)
  const ask = value => ui.run(`$('ask_where').checked = ${value}; $('ask_where').dispatchEvent(new Event('change', { bubbles: true }))`)
  await until('settings', () => ui.run(`!$('settings').hidden && !$('ask_where').checked`))
  await ask(true)
  await sleep(300)
  await open('four')
  const four = await page('four'), chosen = join(profile, 'chosen.txt')
  await click(four, 'small')
  await giveFile(pid, chosen)
  await newest('chosen.txt', 'done')
  assert.equal(readFileSync(chosen, 'utf8'), 'hello')
  await ask(false)
  step('it asks for the place if the user wants that')

  await click(four, 'file')
  await sleep(2000)
  // The engine shows this dialog, in a process that it starts for that.
  const engine = execFileSync('powershell', ['-NoProfile', '-Command', `$ids = @(${pid}); $all = Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'"
    for ($i = 0; $i -lt 3; $i++) { $ids += @($all | ? { $ids -contains $_.ParentProcessId -and $ids -notcontains $_.ProcessId } | % ProcessId) }
    $ids -join ','`], { encoding: 'utf8' }).trim().split(',')
  await giveFile(engine, chosen)
  await until('chosen file', async () => await four.run(`document.getElementById('file').files[0]?.name`) === 'chosen.txt')
  assert.equal(await four.run(`document.getElementById('file').files[0].text()`), 'hello')
  step('a page gets the file that the user picks for it')

  await open('five')
  await click(await page('five'), 'slow')
  await newest('slow-five.bin', 'running')
  const asked = answer(pid)
  await ui.run(`send('close_window')`)
  assert.match(await asked, /Még fut egy letöltés/)
  await Promise.race([exited, sleep(8000).then(() => { throw new Error('still running') })])
  step('leaving in the middle of a download asks first')
} finally {
  await stop()
  close()
}
