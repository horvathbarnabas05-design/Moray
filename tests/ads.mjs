// Ads that no address gives away: inside YouTube's data, and added while scrolling.
// The YouTube page is a made-up one, so nothing leaves this computer.
// Usage: node tests/ads.mjs [path to hellbender.exe]
import assert from 'node:assert/strict'
import { launch, serve, sleep, step, until } from './driver.mjs'

const DATA = `{"adPlacements":[1],"adSlots":[1],"playerAds":[1],"title":"video"}`
const VIDEO = `<title>Video</title><script>var ytInitialPlayerResponse = ${DATA}</script>`
const { base, close } = await serve((request, response) =>
  response.end('<title>Feed</title><p id=text>text</p><p class=banner>ad</p>'))
const browser = await launch(`${base}/`, { port: 9348, filters: '##.banner\n###late-ad\n' })
const { ui, targets, connect, stop } = browser

try {
  const tab = await connect(await until('page', async () => (await targets()).find(t => t.url === `${base}/`)))
  const shown = selector => tab.run(`document.querySelector('${selector}').getClientRects().length > 0`)
  await until('banner hidden', async () => !(await shown('.banner')) && (await shown('#text')))
  await tab.run(`document.body.insertAdjacentHTML('beforeend', '<div><p id=late-ad>ad</p><p id=more>text</p></div>')`)
  await until('late ad hidden', async () => !(await shown('#late-ad')) && (await shown('#more')))
  step('an ad that arrives later is hidden too')

  await tab.run(`chrome.webview.postMessage('junk'); chrome.webview.postMessage([['x{}</style>'], [7]]);
    chrome.webview.postMessage({ cmd: 'new_tab' }); 1`)
  await sleep(500)
  assert.equal(await ui.run(`document.querySelectorAll('.tab').length`), 1)
  step('nonsense and commands from a page are ignored')

  const socket = new WebSocket((await targets()).find(t => t.url === `${base}/`).webSocketDebuggerUrl)
  await new Promise(done => { socket.onopen = done })
  let id = 0
  const send = (method, params) => socket.send(JSON.stringify({ id: ++id, method, params }))
  socket.onmessage = ({ data }) => {
    const { method, params } = JSON.parse(data)
    if (method === 'Fetch.requestPaused') send('Fetch.fulfillRequest', { requestId: params.requestId, responseCode: 200,
      responseHeaders: [{ name: 'content-type', value: 'text/html' }], body: Buffer.from(VIDEO).toString('base64') })
  }
  send('Fetch.enable', { patterns: [{ urlPattern: 'https://www.youtube.com/*' }] })
  const ads = () => tab.run(`document.title === 'Video' && [ytInitialPlayerResponse, JSON.parse('${DATA}')]
    .map(data => 'adPlacements' in data || 'adSlots' in data || 'playerAds' in data || data.title !== 'video').join()`)
  await ui.run(`address.value = 'https://www.youtube.com/watch?v=1'; $('bar').requestSubmit()`)
  await until('clean video', async () => (await ads()) === 'false,false')
  step('YouTube gets its data without the ads')

  await until('address', () => ui.run(`address.value.includes('youtube') && !$('shield').disabled`))
  await ui.run(`send('toggle_blocking')`)
  await until('untouched video', async () => (await ads()) === 'true,true')
  await ui.run(`send('toggle_blocking')`)
  await until('clean again', async () => (await ads()) === 'false,false')
  step('the shield switches this off and on')
  socket.close()
} finally {
  await stop()
  close()
}
