// What the shield stopped: on this page, and over the last month.
// Usage: node tests/report.mjs [path to hellbender.exe] [screenshot folder]
import assert from 'node:assert/strict'
import { writeFileSync } from 'node:fs'
import { launch, serve, sleep, step, until } from './driver.mjs'

// These hosts are never asked: the filter stops the requests before that.
const ADS = ['https://www.google-analytics.com/a.js', 'https://ad.doubleclick.net/b.js', 'https://static.criteo.net/c.js']
const { base, close } = await serve((request, response) =>
  response.end(`<title>${request.url.slice(1)}</title>${request.url === '/ads' ? ADS.map(url => `<script src="${url}"></script>`).join('') : ''}`))
const filters = ADS.map(url => `||${new URL(url).host}^\n`).join('')
let browser = await launch(`${base}/none`, { port: 9373, filters })
const { profile } = browser
let { ui } = browser
const go = async name => {
  await ui.run(`address.value = '${base}/${name}'; $('bar').requestSubmit()`)
  await until(name, async () => (await ui.run(`document.querySelector('.active .name').textContent`)) === name)
}
const list = () => ui.run(`$('stopped').hidden ? null : [...$('stopped').children].map(row => [...row.querySelectorAll('span')].map(s => s.textContent).join(' ')).join('|')`)
const month = () => ui.run(`$('start').hidden ? null : [...document.querySelectorAll('.report p, .report div')].map(e => e.textContent).join('|')`)
const shoot = async name => process.argv[3] &&
  writeFileSync(`${process.argv[3]}/${name}.png`, Buffer.from((await ui.call('Page.captureScreenshot')).data, 'base64'))

try {
  await until('page', async () => (await ui.run(`document.querySelector('.active .name')?.textContent`)) === 'none')
  await sleep(500) // the filters
  await ui.run(`$('shield').click()`)
  await until('nothing yet', async () => /nem volt mit/.test(await list()))
  await go('ads')
  const wanted = '3 reklám- és követőkérés megállítva ezen az oldalon|2 Google|1 Criteo'
  await until('counted by company', async () => (await list()) === wanted)
  await until('room for the list', () => ui.run(`innerHeight >= $('stopped').lastChild.getBoundingClientRect().bottom`), 1)
  await shoot('shield')
  await go('none')
  await until('a new page starts from nothing', async () => /nem volt mit/.test(await list()))
  step('the shield tells what it stopped on this page')

  await go('ads')
  await until('again', async () => (await list()) === wanted)
  await ui.run(`$('protect').click()`)
  await until('off', async () => /ki van kapcsolva/.test(await list()) && await ui.run(`$('shield').getAttribute('aria-pressed') === 'false'`))
  await sleep(300) // the page without protection must be over, or its requests count too
  await until('loaded', () => ui.run(`!$('field').classList.contains('busy')`))
  await ui.run(`$('protect').click()`)
  await until('on again', async () => (await list()) === wanted)
  step('protection is switched off and on from there')

  await ui.run(`$('new').click()`)
  await until('the month', async () => /30 napban 9 /.test(await month()) && /Google6.*Criteo3/.test(await month()))
  await shoot('month')
  await browser.stop(true)
  browser = await launch(null, { port: 9373, profile, filters })
  ui = browser.ui
  await until('strip', () => ui.run(`!!document.querySelector('.tab')`))
  await ui.run(`$('new').click()`)
  await until('kept', async () => /30 napban \d+ /.test(await month()))
  step('the start page adds up the month, also after a restart')

  // It shares the engine with the first window, and so the port.
  await ui.run(`send('private_window')`)
  const secret = { ui: await until('private window', async () => {
    for (const target of (await browser.targets()).filter(t => t.title === 'Hellbender UI')) {
      const strip = await browser.connect(target)
      if (await strip.run(`document.documentElement.classList.contains('private') && !!document.querySelector('.tab')`)) return strip
      strip.close()
    }
  }) }
  try {
    await sleep(500) // the filters
    const before = await month()
    await secret.ui.run(`address.value = '${base}/ads'; $('bar').requestSubmit()`)
    await until('loaded', async () => (await secret.ui.run(`document.querySelector('.active .name').textContent`)) === 'ads')
    await sleep(500)
    await secret.ui.run(`$('shield').click()`)
    await until('counted there', () => secret.ui.run(`/^3 /.test($('stopped').textContent)`))
    await secret.ui.run(`$('new').click()`)
    await sleep(500)
    await ui.run(`$('new').click()`)
    await sleep(500)
    assert.equal(await month(), before)
    step('a private window counts for itself only')
  } finally {
    await secret.ui.run(`send('close_window')`).catch(() => {})
  }
} finally {
  await browser.stop()
  close()
}
