// Shows only the text and pictures of an article, over the page. Run again to close it.
// Answers false if the page has no article.
(() => {
  if (window.__morayReader) return window.__morayReader(), true
  const shown = element => element.checkVisibility()
  const paragraphs = [...document.querySelectorAll('p')].filter(p => shown(p) && !p.closest('a, aside, footer, nav, form, dialog, [role=dialog]'))
    .map(p => [p, p.innerText.trim().length]).filter(([, length]) => length > 40)
  const weigh = box => paragraphs.reduce((sum, [p, length]) => sum + (box.contains(p) ? length : 0), 0)
  const all = weigh(document)
  if (all < 400) return false

  // Go down from the largest article, or the whole page, while one part holds nearly all of the text.
  const best = [...document.querySelectorAll('article, main, [role=main]')].map(box => [box, weigh(box)])
    .sort(([a, x], [b, y]) => y - x || (a.contains(b) ? 1 : -1))[0]
  let root = best?.[1] > all * .4 ? best[0] : document.body
  for (let next = root; next;) {
    root = next
    const total = weigh(root)
    next = [...root.children].find(child => child.localName !== 'p' && weigh(child) > total * .85)
  }

  // The copy is built from scratch with nothing but text, links and pictures.
  const KEEP = new Set(['p', 'h2', 'h3', 'h4', 'h5', 'h6', 'ul', 'ol', 'li', 'blockquote', 'pre', 'code', 'em', 'i', 'strong', 'b', 'br', 'hr',
    'sub', 'sup', 'figure', 'figcaption', 'table', 'thead', 'tbody', 'tr', 'th', 'td', 'a', 'img', 'div', 'dl', 'dt', 'dd'])
  const DROP = 'script, style, noscript, template, nav, aside, footer, form, button, input, select, textarea, iframe, svg, dialog, [role=dialog], [aria-hidden=true], [role=navigation], [role=complementary], .mw-editsection'
  const web = address => /^https?:$/.test(URL.parse(address, document.baseURI)?.protocol)
  const heading = [...document.querySelectorAll('h1')].find(h => shown(h) && h.innerText.trim())
  const isLinkList = element => {
    const text = element.innerText?.trim().length ?? 0
    const linked = [...element.querySelectorAll('a')].reduce((sum, a) => sum + a.innerText.trim().length, 0)
    return ['ul', 'ol', 'div', 'section'].includes(element.localName) && text > 0 && linked > text * .7
      && element.querySelectorAll('a').length > 1
  }
  const copy = (from, to) => {
    for (const node of from.childNodes) {
      if (node.nodeType === Node.TEXT_NODE) { to.append(node.data); continue }
      if (node.nodeType !== Node.ELEMENT_NODE || node === heading || node.matches(DROP)) continue
      if (node.localName === 'img') {
        const now = node.currentSrc || node.src, lazy = node.dataset.src || node.dataset.original
        const waiting = lazy && !web(now) // only a placeholder so far
        const source = waiting ? URL.parse(lazy, document.baseURI)?.href : now
        if (!source || !web(source) || (!waiting && node.naturalWidth && node.naturalWidth < 100)) continue
        to.append(Object.assign(document.createElement('img'), { src: source, alt: node.alt, loading: 'lazy' }))
        continue
      }
      if (node.localName !== 'br' && !shown(node) && getComputedStyle(node).display !== 'contents') continue
      if (isLinkList(node)) continue
      const tag = node.localName === 'h1' ? 'h2' : node.localName === 'section' || node.localName === 'article' ? 'div' : node.localName
      if (!KEEP.has(tag)) { copy(node, to); continue }
      const part = document.createElement(tag)
      if (tag === 'a' && web(node.href)) part.href = node.href
      copy(node, part)
      if (tag === 'br' || tag === 'hr' || part.textContent.trim() || part.querySelector('img')) to.append(part)
    }
  }
  const article = document.createElement('article')
  const title = heading?.innerText.trim() || document.querySelector('meta[property="og:title"]')?.content || document.title
  article.append(Object.assign(document.createElement('h1'), { textContent: title }))
  article.append(Object.assign(document.createElement('p'), { className: 'site', textContent: location.hostname.replace(/^www\./, '') }))
  copy(root, article)
  if (article.textContent.length < 400) return false

  const host = document.createElement('div')
  host.style.cssText = 'all: initial; position: fixed; inset: 0; z-index: 2147483647'
  const shadow = host.attachShadow({ mode: 'closed' }), sheet = new CSSStyleSheet
  sheet.replaceSync(`
    main { --paper: light-dark(#fbfafd, #0c0b11); --ink: light-dark(#1b1826, #dddae6); --dim: light-dark(#56516a, #aba6bb);
      --edge: light-dark(#7c778d, #716b86); --accent: light-dark(#5a24cf, #a98bf5); --raised: light-dark(#eeedf2, #17151f);
      position: absolute; inset: 0; overflow-y: auto; outline: 0; color-scheme: light dark; background: var(--paper); color: var(--ink);
      font: 20px/1.6 "Sitka Text", Georgia, serif; overflow-wrap: break-word }
    main.light { color-scheme: only light } main.dark { color-scheme: dark }
    main.sepia { color-scheme: only light; --paper: #f5ecd9; --ink: #3a2d1c; --dim: #6b5a42; --edge: #8a775b; --accent: #7a3f00; --raised: #eaddc3 }
    main.sans { font-family: "Segoe UI Variable Text", "Segoe UI", sans-serif }
    article { max-width: 66ch; margin: 0 auto; padding: 24px 24px 96px }
    h1, h2, h3, h4, h5, h6 { font-family: "Segoe UI Variable Display", "Segoe UI", sans-serif; line-height: 1.25; margin: 1.6em 0 .5em; text-wrap: balance }
    h1 { font-size: 1.9em; margin: 0 0 8px } h2 { font-size: 1.35em } h3 { font-size: 1.15em } h4, h5, h6 { font-size: 1em }
    .site, figcaption { color: var(--dim); font-size: .8em } .site { margin: 0 0 32px }
    p { margin: 0 0 1.1em } figure { margin: 1.6em 0 } img { display: block; max-width: 100%; height: auto; margin: 0 auto; border-radius: 6px }
    a { color: var(--accent) } blockquote { margin: 1.4em 0; padding-left: 20px; border-left: 3px solid var(--accent) }
    pre { overflow-x: auto; padding: 12px 16px; background: var(--raised) } pre, code { font: .8em/1.5 Consolas, monospace }
    pre code { font-size: 1em }
    table { display: block; overflow-x: auto; border-collapse: collapse; font-size: .85em } td, th { padding: 6px 10px; border: 1px solid var(--edge) }
    nav { position: sticky; z-index: 1; top: 0; display: flex; flex-wrap: wrap; justify-content: flex-end; align-items: center; gap: 6px; padding: 12px 24px; background: var(--paper);
      font: 14px "Segoe UI Variable Text", "Segoe UI", sans-serif }
    button { min-width: 36px; height: 34px; padding: 0 12px; border: 1px solid var(--edge); border-radius: 8px; background: var(--raised); color: inherit; font: inherit }
    button:hover:enabled { background: color-mix(in srgb, currentColor 14%, var(--raised)) }
    button:disabled { opacity: .4 }
    button[aria-pressed=true] { border-color: var(--accent); box-shadow: inset 0 0 0 1px var(--accent) }
    .gap { margin-left: 10px }
    .serif { font-family: "Sitka Text", Georgia, serif }
    .paper { min-width: 0; width: 34px; padding: 0; border-radius: 50% }
    .paper.auto { background: linear-gradient(135deg, #fbfafd 50%, #0c0b11 50%) } .paper.light { background: #fbfafd } .paper.sepia { background: #f5ecd9 } .paper.dark { background: #0c0b11 }
    :focus-visible { outline: 2px solid var(--accent); outline-offset: 2px }`)
  shadow.adoptedStyleSheets = [sheet]
  const main = Object.assign(document.createElement('main'), { tabIndex: -1 }), bar = document.createElement('nav')
  const [smaller, larger, serif, sans, auto, light, sepia, dark, close] = TEXTS
  const SIZES = [16, 18, 20, 23, 26, 30], look = LOOK
  let tell = null, fresh = false // who waits for the next change, or a change nobody has heard of yet
  const button = (text, title, className, change, isOn) => {
    const button = Object.assign(document.createElement('button'), { textContent: text, title, ariaLabel: title, className })
    button.onclick = () => { change(); show(); fresh = !tell; tell?.(look); tell = null }
    button.show = () => { if (isOn) button.ariaPressed = isOn() }
    return button
  }
  const step = by => () => { look.size = SIZES[SIZES.findIndex(size => size >= look.size) + by] ?? look.size }
  const font = (name, title, className) => button('Aa', title, className, () => { look.font = name }, () => look.font === name)
  const paper = (name, title, gap = '') => button('', title, `paper ${name}${gap}`, () => { look.paper = name }, () => look.paper === name)
  const small = button('A−', smaller, '', step(-1)), large = button('A+', larger, '', step(1))
  const buttons = [small, large, font('serif', serif, 'serif gap'), font('sans', sans, ''),
    paper('auto', auto, ' gap'), paper('light', light), paper('sepia', sepia), paper('dark', dark)]
  const show = () => {
    main.className = `${look.font} ${look.paper}`
    main.style.fontSize = look.size + 'px'
    small.disabled = look.size <= SIZES[0]
    large.disabled = look.size >= SIZES.at(-1)
    for (const button of buttons) button.show()
  }
  show()
  const end = Object.assign(document.createElement('button'), { textContent: close, className: 'gap' })
  bar.append(...buttons, end)
  main.append(bar, article)
  shadow.append(main)

  const overflow = document.documentElement.style.overflow
  const key = event => { if (event.key === 'Escape') { event.stopImmediatePropagation(); leave() } }
  const leave = () => {
    host.remove()
    document.documentElement.style.overflow = overflow
    removeEventListener('keydown', key, true)
    navigation.removeEventListener('navigate', leave)
    delete window.__morayReader
    tell?.()
  }
  end.onclick = leave
  leave.look = () => new Promise(done => { fresh ? done(look) : tell = done; fresh = false })
  addEventListener('keydown', key, true)
  navigation.addEventListener('navigate', leave) // the page under it changes, as on sites that never reload
  Object.defineProperty(window, '__morayReader', { value: leave, configurable: true })
  document.documentElement.style.overflow = 'hidden'
  document.documentElement.append(host)
  main.focus()
  return true
})()
