// What the user changes in one window shows at once in the others.
// Usage: node tests/together.mjs [path to moray.exe]
import { launch, serve, sleep, step, until } from './driver.mjs'

const { base, close } = await serve((request, response) => response.end(`<title>${request.url.slice(1)}</title>
  <style>body { margin: 0 } .box { height: 100px }</style><div class="box">The eel waits.</div><p>text`))
const browser = await launch(`${base}/one`, { port: 9542 })
const { ui } = browser
const page = (path, not) => until(path, async () => {
  const target = (await browser.targets()).find(t => t.url === base + path && t.id !== not)
  return target && Object.assign(await browser.connect(target), { id: target.id })
})
const press = async (tab, key, code) => {
  for (const type of ['rawKeyDown', 'keyUp'])
    await tab.call('Input.dispatchKeyEvent', { type, key, windowsVirtualKeyCode: code, nativeVirtualKeyCode: code, modifiers: 2 })
}
try {
  await until('strip', () => ui.run(`!!document.querySelector('.tab')`))
  const strips = async () => (await browser.targets()).filter(t => t.title === 'Moray UI')
  const [first] = await strips()
  await ui.run(`send('open_tab', { url: '${base}/two' })`)
  const two = await page('/two')
  await until('both', () => ui.run(`url === '${base}/two'`))
  await ui.run(`send('carry_tab', { id: active, x: 300, y: 400 }); send('put_tab_down')`)
  const other = await browser.connect(await until('a second window', async () => (await strips()).find(t => t.id !== first.id)))
  await until('one page each', async () => await ui.run('url') === `${base}/one` && await other.run('url') === `${base}/two`)
  const one = await page('/one')

  const size = tab => tab.run('devicePixelRatio'), usual = await size(two)
  await until('zoomed', async () => {
    if (await size(two) > usual) return true
    await press(two, '+', 107)
    await sleep(300)
  })
  await until('zoomed in the other window', async () => await size(one) === await size(two))
  step('a site has one size in every window')

  const seen = tab => tab.run(`document.querySelector('.box').checkVisibility()`)
  await ui.run(`send('toggle_hiding')`)
  await until('picking', () => one.run(`!!window.__morayPick`))
  for (const type of ['mouseMoved', 'mousePressed', 'mouseReleased'])
    await one.call('Input.dispatchMouseEvent', { type, x: 50, y: 50, button: 'left', clickCount: 1 })
  await until('hidden in both', async () => !await seen(one) && !await seen(two))
  await ui.run(`send('restore_hidden', { all: true })`)
  await until('back in both', async () => await seen(one) && await seen(two))
  await ui.run(`send('toggle_hiding')`)
  step('so does what the user hides')

  const drawn = tab => tab.run(`[...CSS.highlights.get('moray') ?? []].join()`)
  await one.run(`getSelection().selectAllChildren(document.querySelector('.box'))`)
  await ui.run(`send('mark', { note: false })`)
  await until('highlighted', async () => await drawn(one) === 'The eel waits.')
  await other.run(`send('go', { text: '${base}/one' })`)
  const copy = await page('/one', one.id)
  await until('here too', async () => await drawn(copy) === 'The eel waits.')
  await ui.run(`send('toggle_marks')`)
  await until('listed', () => ui.run(`!!$('passages').querySelector('.remove')`))
  await ui.run(`$('passages').querySelector('.remove').click(); send('toggle_marks')`)
  await until('gone from both', async () => await drawn(one) === '' && await drawn(copy) === '')
  step('a highlight goes from every window')

  await ui.run(`send('open_tab', { url: '${base}/secret' })`)
  await until('opened', () => ui.run(`url === '${base}/secret'`))
  await ui.run(`send('close', { id: active })`)
  await until('closed', () => ui.run(`document.querySelectorAll('.tab').length === 1`))
  await ui.run(`send('forget', { url: '${base}/secret', text: '' }); send('reopen_tab')`)
  await sleep(1500)
  if ((await browser.targets()).some(t => t.url === `${base}/secret`)) throw new Error('it opened again')
  step('a page that the user removes from the suggestions cannot be opened again as a closed tab')
} finally {
  await browser.stop()
  close()
}
