// The bar takes the colour of the site, and whatever that is, its text stays readable.
// Usage: node tests/colour.mjs [path to moray.exe]
import assert from 'node:assert/strict'
import { launch, serve, sleep, step, until } from './driver.mjs'

const PAGES = {
  '/named': '<meta name="theme-color" media="(width: 1px)" content="#00f"><meta name="theme-color" content="oklch(0.5 0.2 25)">',
  '/header': '<body style="margin:0"><header style="background:#ffd400;height:80px"><p>Head</p></header>',
  '/grey': '<meta name="theme-color" content="#1e2327">',
  '/bad': '<meta name="theme-color" content="red}body{display:none">',
}
const { base, close } = await serve((request, response) => response.end(`<title>${request.url.slice(1)}</title>${PAGES[request.url] ?? ''}`))
const browser = await launch(`${base}/named`, { port: 9371 })
const { ui } = browser
const face = () => ui.run(`document.documentElement.style.getPropertyValue('--face')`)
const title = () => ui.run(`document.querySelector('.tab.active .name')?.textContent`)
const go = async name => {
  await ui.run(`address.value = '${base}/${name}'; $('bar').requestSubmit()`)
  await until(name, async () => (await title()) === name)
}

try {
  await until('colour named by the page', async () => /^rgb\(1\d\d,\d+,\d+\)$/.test(await face()))
  await go('header')
  await until('colour at the top', async () => (await face()) === 'rgb(255,212,0)')
  for (const name of ['grey', 'bad']) {
    await go(name)
    await until(`own colours on ${name}`, async () => (await face()) === '')
    await go('header')
    await until('yellow again', async () => (await face()) !== '')
  }
  await ui.run(`$('new').click()`)
  await until('own colours on a new tab', async () => (await face()) === '')
  await ui.run(`document.querySelector('.name').click()`)
  await until('yellow with its tab', async () => (await face()) !== '')
  await ui.run(`send('toggle_overview')`)
  await until('own colours over the page', async () => (await face()) === '')
  await ui.run(`send('toggle_overview')`)
  await until('yellow again', async () => (await face()) !== '')
  step('the bar follows the site, but stays itself on grey pages and its own')

  // Every pair of text and background in the bar, over the whole range of colours.
  const worst = await ui.run(`(() => {
    const pen = Object.assign(document.createElement('canvas'), { width: 1, height: 1 }).getContext('2d', { willReadFrequently: true })
    const probe = document.body.appendChild(document.createElement('i'))
    const light = name => {
      probe.style.color = 'var(' + name + ')'
      pen.fillStyle = getComputedStyle(probe).color
      pen.fillRect(0, 0, 1, 1)
      const [r, g, b] = [...pen.getImageData(0, 0, 1, 1).data].map(p => p / 255).map(p => p <= 0.04045 ? p / 12.92 : ((p + 0.055) / 1.055) ** 2.4)
      return 0.2126 * r + 0.7152 * g + 0.0722 * b
    }
    const worst = {}
    for (let r = 0; r <= 255; r += 51) for (let g = 0; g <= 255; g += 51) for (let b = 0; b <= 255; b += 51) {
      paint([r, g, b])
      for (const pair of ['--text --face', '--on-river --river', '--text --field', '--dim --face', '--dim --field', '--text --raised', '--dim --raised', '--field --face']) {
        const [one, two] = pair.split(' ').map(light).sort((a, b) => b - a), ratio = (one + 0.05) / (two + 0.05)
        if (!(ratio >= worst[pair]?.[0])) worst[pair] = [Number(ratio.toFixed(2)), [r, g, b].join()]
      }
    }
    probe.remove(); paint(null)
    return worst })()`)
  for (const pair of ['--text --face', '--on-river --river', '--text --field', '--text --raised']) assert.ok(worst[pair][0] >= 4.5, pair)
  for (const pair of ['--dim --face', '--dim --field', '--dim --raised']) assert.ok(worst[pair][0] >= 3, pair)
  assert.ok(worst['--field --face'][0] >= 1.2, 'the open tab stands out: ' + worst['--field --face'])
  step('text is readable on every colour')

  await go('header')
  await ui.run(`send('toggle_settings')`)
  await until('settings', () => ui.run(`!$('settings').hidden`))
  await ui.run(`$('tint').checked = false; $('tint').dispatchEvent(new Event('change', { bubbles: true }))`)
  await sleep(300)
  await ui.run(`send('toggle_settings')`)
  await until('back on the page', () => ui.run(`$('settings').hidden`))
  await until('own colours', async () => (await face()) === '')
  step('it can be switched off')
} finally {
  await browser.stop()
  close()
}
