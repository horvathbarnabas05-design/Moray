// The reader view: only the article, nothing that could run, and no trace after closing.
// Usage: node tests/reader.mjs [path to hellbender.exe]
import assert from 'node:assert/strict'
import { answer, launch, serve, step, until } from './driver.mjs'

const PNG = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==', 'base64')
const text = word => `${word} `.repeat(40)
const pages = {
  '/article': `<title>Lap</title><nav><a href=/a>Menu</a></nav><div class=wrap><div class=story><h1>A cím</h1>
    <p>${text('first')}<a href="/next" onclick="window.hacked=1">link</a> <a href="javascript:window.hacked=1">bad</a></p>
    <p hidden>${text('invisible')}</p>
    <figure><img data-src="/photo.png" src="data:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7" onerror="window.hacked=1"><figcaption>Kép</figcaption></figure>
    <ul><li><a href=/x>Related one</a></li><li><a href=/y>Related two</a></li></ul>
    <div>Loose text</div><p>${text('second')}</p><script>window.ran = (window.ran ?? 0) + 1</script></div>
    <aside><p>${text('sidebar')}</p></aside></div><footer><p>${text('footer')}</p></footer>`,
  '/shop': '<title>Bolt</title><p>Kosár</p>',
}
const { base, close } = await serve((request, response) => {
  if (request.url.endsWith('.png')) return response.writeHead(200, { 'content-type': 'image/png' }).end(PNG)
  response.setHeader('content-security-policy', "style-src 'none'; img-src 'self' data:") // must not matter
  response.end(pages[request.url] ?? '')
})
const browser = await launch(`${base}/article`, { port: 9354 })
const { ui, targets, connect } = browser
try {
  await until('title', () => ui.run(`document.querySelector('.active .name')?.textContent === 'Lap'`))
  const page = await connect(await until('page', async () => (await targets()).find(t => t.url === `${base}/article`)))
  // The shadow root is closed to the page, so look through the debugger.
  const view = async () => {
    const { root } = await page.call('DOM.getDocument', { depth: -1, pierce: true })
    const find = node => node.shadowRootType === 'closed' ? node
      : [...node.shadowRoots ?? [], ...node.children ?? []].reduce((found, child) => found ?? find(child), undefined)
    const shadow = find(root)
    return shadow ? (await page.call('DOM.getOuterHTML', { nodeId: shadow.nodeId })).outerHTML : ''
  }
  await page.call('DOM.enable')
  assert.deepEqual(await page.run('[window.hacked ?? 0, window.ran]'), [0, 1], 'before')
  await ui.run(`send('toggle_reader')`)
  const html = await until('reader', view)
  for (const word of ['A cím', 'first', 'second', 'Loose text', 'Kép', `${base}/photo.png`, `${base}/next`]) assert.ok(html.includes(word), word)
  for (const word of ['invisible', 'sidebar', 'footer', 'Related', 'Menu', 'javascript:', 'onclick', 'onerror', '<script']) assert.ok(!html.includes(word), word)
  assert.deepEqual(await page.run('[window.hacked ?? 0, window.ran]'), [0, 1])
  step('only the article is shown, without its scripts')

  await page.call('Input.dispatchKeyEvent', { type: 'keyDown', key: 'Escape', code: 'Escape', windowsVirtualKeyCode: 27 })
  await until('closed', async () => !(await view()))
  await ui.run(`send('toggle_reader')`)
  await until('open again', view)
  await ui.run(`send('toggle_reader')`)
  await until('closed by the button', async () => !(await view()))
  assert.equal(await page.run('document.documentElement.style.overflow'), '')
  step('Escape and the button close it')

  await ui.run(`address.value = '${base}/shop'; $('bar').requestSubmit()`)
  await until('shop', () => ui.run(`document.querySelector('.active .name').textContent === 'Bolt'`))
  const box = answer(browser.pid)
  await ui.run(`send('toggle_reader')`)
  assert.match(await box, /nem találtam cikket/)
  step('a page without an article says so')
} finally {
  await browser.stop()
  close()
}
