// Shows only the text and pictures of an article, over the page. Run again to close it.
// Answers false if the page has no article.
(() => {
  if (window.__hellbenderReader) return window.__hellbenderReader(), true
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
    main { position: absolute; inset: 0; overflow-y: auto; outline: 0; color-scheme: light dark; background: light-dark(#e6edeb, #121c1e);
      color: light-dark(#12282b, #dbe5e3); font: 20px/1.6 "Sitka Text", Georgia, serif; overflow-wrap: break-word }
    article { max-width: 66ch; margin: 0 auto; padding: 64px 24px 96px }
    h1, h2, h3, h4, h5, h6 { font-family: Bahnschrift, "Segoe UI Variable Display", sans-serif; line-height: 1.25; margin: 1.6em 0 .5em; text-wrap: balance }
    h1 { font-size: 38px; margin: 0 0 8px } h2 { font-size: 27px } h3 { font-size: 23px } h4, h5, h6 { font-size: 20px }
    .site, figcaption { color: light-dark(#4f6668, #93a9a8); font-size: 16px } .site { margin: 0 0 32px }
    p { margin: 0 0 1.1em } figure { margin: 1.6em 0 } img { display: block; max-width: 100%; height: auto; margin: 0 auto; border-radius: 6px }
    a { color: light-dark(#8a5700, #f2b33d) } blockquote { margin: 1.4em 0; padding-left: 20px; border-left: 3px solid #f2b33d }
    pre { overflow-x: auto; padding: 12px 16px; background: light-dark(#fff, #1d2a2d) } pre, code { font: 16px/1.5 Consolas, monospace }
    table { display: block; overflow-x: auto; border-collapse: collapse; font-size: 17px } td, th { padding: 6px 10px; border: 1px solid light-dark(#7d9294, #5d7476) }
    button { position: fixed; top: 16px; right: 32px; height: 36px; padding: 0 16px; border: 1px solid light-dark(#7d9294, #5d7476); border-radius: 7px;
      background: light-dark(#fff, #1d2a2d); color: inherit; font: 14px "Segoe UI Variable Text", "Segoe UI", sans-serif }
    :focus-visible { outline: 2px solid light-dark(#8a5700, #f2b33d) }`)
  shadow.adoptedStyleSheets = [sheet]
  const main = Object.assign(document.createElement('main'), { tabIndex: -1 })
  const close = Object.assign(document.createElement('button'), { textContent: 'Bezárás (Esc)' })
  main.append(article, close)
  shadow.append(main)

  const overflow = document.documentElement.style.overflow
  const key = event => { if (event.key === 'Escape') { event.stopImmediatePropagation(); leave() } }
  const leave = () => {
    host.remove()
    document.documentElement.style.overflow = overflow
    removeEventListener('keydown', key, true)
    navigation.removeEventListener('navigate', leave)
    delete window.__hellbenderReader
  }
  close.onclick = leave
  addEventListener('keydown', key, true)
  navigation.addEventListener('navigate', leave) // the page under it changes, as on sites that never reload
  Object.defineProperty(window, '__hellbenderReader', { value: leave, configurable: true })
  document.documentElement.style.overflow = 'hidden'
  document.documentElement.append(host)
  main.focus()
  return true
})()
