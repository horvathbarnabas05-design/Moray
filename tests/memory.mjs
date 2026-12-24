// The memory list shows real numbers, and its button gives memory back without losing typed text.
// Usage: node tests/memory.mjs [path to hellbender.exe]
import assert from 'node:assert/strict'
import { launch, serve, step, until } from './driver.mjs'

const { base, hits, close } = await serve((request, response) => {
  const name = request.url.slice(1)
  const fill = name === 'big' ? '<script>window.keep = new Uint8Array(150e6).fill(7)</script>' : ''
  response.end(`<title>${name}</title><textarea id=draft></textarea>${fill}`)
})
const browser = await launch(`${base}/big`, { port: 9352 })
const { ui, targets, connect } = browser
try {
  const open = async (name, host = base) => {
    await ui.run(`$('new').click()`)
    await until('blank tab', () => ui.run(`document.querySelector('.active .name').textContent === 'Új lap'`))
    await ui.run(`address.value = '${host}/${name}'; $('bar').requestSubmit()`)
    await until(name, () => ui.run(`document.querySelector('.active .name').textContent === '${name}'`))
  }
  await until('big', () => ui.run(`document.querySelector('.active .name')?.textContent === 'big'`))
  await open('draft', base.replace('127.0.0.1', 'localhost'))
  const draft = await connect(await until('draft page', async () => (await targets()).find(t => t.url.endsWith('/draft'))))
  await draft.run(`document.querySelector('#draft').focus()`)
  await draft.call('Input.insertText', { text: 'unsent' })
  draft.close()
  await open('last')

  await ui.run(`send('toggle_memory')`)
  const row = name => ui.run(`(row => row && { mb: Number(row.querySelector('.bytes').textContent.replace(/\\D/g, '')),
    note: row.querySelector('.note')?.textContent, button: !!row.querySelector('button') })(
    [...document.querySelectorAll('#memory > div')].find(row => row.querySelector('.title')?.textContent === '${name}'))`)
  const big = await until('big in the list', async () => { const found = await row('big'); return found?.mb > 60 && found })
  const sum = await ui.run(`Number(document.querySelector('#memory .bytes').textContent.replace(/\\D/g, ''))`)
  assert.ok(sum > big.mb, `${sum} > ${big.mb}`)
  assert.match((await row('last')).note, /előtted/)
  assert.ok(await ui.run(`$('memory').getBoundingClientRect().bottom <= innerHeight + 1`), 'the list fits')
  console.log(`   big page ${big.mb} MB of ${sum} MB`)
  step('the list shows what each tab uses')

  const free = name => ui.run(`[...document.querySelectorAll('#memory button')].find(b => b.getAttribute('aria-label') === 'Elaltatás: ${name}').click()`)
  await free('big')
  await until('big freed', async () => { const now = await row('big'); return now?.mb === 0 && !now.button })
  assert.ok(!(await targets()).some(t => t.url === `${base}/big`))
  step('the button frees a background tab')

  await free('draft')
  await until('draft only sleeps', async () => /Beírt szöveg/.test((await row('draft'))?.note))
  assert.ok((await targets()).some(t => t.url.endsWith('/draft')))
  step('a tab with typed text only sleeps')

  await ui.run(`send('toggle_memory')`)
  await until('closed', () => ui.run(`$('memory').hidden && innerHeight < 100`))
  await ui.run(`document.querySelector('.name').click()`)
  await until('loads again', () => hits.filter(url => url === '/big').length === 2)
  step('the list closes and a freed tab loads again')
} finally {
  await browser.stop()
  close()
}
