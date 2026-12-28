// Hiding page elements by clicking them, and taking it back. Also the notice about a new version.
// Usage: node tests/hide.mjs [path to moray.exe]
import assert from 'node:assert/strict'
import { launch, serve, sleep, step, until } from './driver.mjs'

const { base, close } = await serve((request, response) => response.end(`<title>${request.url.slice(1)}</title>
  <style>body { margin: 0 } div, a { display: block } .box, .inner, .inner a { width: 300px; height: 100px }</style>
  <script>addEventListener('click', event => { if (!event.target.closest('a')) event.stopImmediatePropagation() }, true) /* like a cookie banner */
  </script>
  <p style="height:40px;margin:0">text</p>
  <div class="box"><div class="inner"><a href="/clicked">advert</a></div></div>
  <div style="height:60px" id="other">other</div>`))
let browser = await launch(`${base}/one`, { port: 9353, release: 'v99.1.0' })
const { profile } = browser
try {
  let { ui } = browser
  const page = async name => browser.connect(await until(name, async () =>
    (await browser.targets()).find(t => t.url === `${base}/${name}`)))
  const shown = (tab, selector) => tab.run(`document.querySelector('${selector}').checkVisibility()`)
  const hint = () => ui.run(`$('hint').textContent`)
  let one = await page('one')
  await until('title', () => ui.run(`document.querySelector('.active .name')?.textContent === 'one'`))
  const click = async (tab, x, y) => {
    for (const type of ['mouseMoved', 'mousePressed', 'mouseReleased'])
      await tab.call('Input.dispatchMouseEvent', { type, x, y, button: 'left', clickCount: 1 })
  }

  await ui.run(`send('toggle_hiding')`)
  await until('picking', async () => /^Kattints/.test(await hint()) && one.run(`!!window.__morayPick`))
  await click(one, 50, 80)
  await until('box hidden', async () => !(await shown(one, '.box')))
  assert.ok(await shown(one, '#other'))
  assert.equal(await one.run('location.pathname'), '/one', 'the click did not reach the link')
  await until('counted', async () => /: 1$/.test(await hint()))
  step('a click hides the whole box, not only the link in it')

  await ui.run(`$('pick').click()`)
  await until('picking again', () => one.run(`!!window.__morayPick`))
  await one.call('Input.dispatchKeyEvent', { type: 'keyDown', key: 'Escape', code: 'Escape', windowsVirtualKeyCode: 27 })
  await until('cancelled', async () => /: 1$/.test(await hint()) && !(await one.run(`!!window.__morayPick`)))
  await one.run(`chrome.webview.postMessage('#other'); 1`)
  await sleep(500)
  assert.ok(await shown(one, '#other'))
  step('Escape cancels, and a page cannot hide anything on its own')

  await browser.stop(true)
  browser = await launch(`${base}/two`, { port: 9353, profile, release: 'v99.1.0' })
  ;({ ui } = browser)
  one = await page('two')
  await until('still hidden', async () => !(await shown(one, '.box')))
  assert.ok(await shown(one, '#other'))
  step('it stays hidden on every page of the site, also after a restart')

  await ui.run(`send('toggle_hiding')`)
  await until('bar', () => ui.run(`!$('hiding').hidden && !$('all').disabled`))
  await ui.run(`$('all').click()`)
  await until('visible again', () => shown(one, '.box'))
  step('it can be shown again without a reload')

  // Sites put every window of theirs into the same frame, such as the login behind a button.
  const open = body => one.run(`document.querySelector('.portal')?.remove(); document.body.insertAdjacentHTML('beforeend',
    '<div class="portal"><div class="overlay" style="position:fixed;inset:0"><div role="dialog" aria-label="Modal" style="width:200px;height:200px">${body}<button aria-label="Close">x</button></div></div></div>'); 1`)
  const advert = '<a href="#" aria-label="Subscribe now">Subscribe</a>', login = '<input name="user" aria-label="Your name">'
  await open(advert)
  await ui.run(`$('pick').click()`)
  await until('picking a window', () => one.run(`!!window.__morayPick`))
  await click(one, 500, 400)
  await until('window hidden', async () => !(await shown(one, '.overlay')))
  await open(login)
  assert.ok(await shown(one, '.overlay'), 'another window in the same frame')
  await open(advert)
  assert.ok(!(await shown(one, '.overlay')), 'the same window again')
  await ui.run(`$('all').click()`)
  step('hiding one window of a site leaves its other windows alone')

  await until('notice', () => ui.run(`$('update').textContent === 'Új változat: 99.1.0' && !$('update').hidden`))
  step('a newer version is announced')
} finally {
  await browser.stop()
  close()
}
