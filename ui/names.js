// Runs in every page: reports its colour, and which classes and ids are on it, so that Rust can hide
// those that belong to ads. Ads often arrive while the user scrolls, so keep watching.
(() => {
  if (window !== top || !window.chrome?.webview) return
  const report = chrome.webview.postMessage.bind(chrome.webview)
  const classes = new Set, ids = new Set
  let waiting = false
  const look = () => {
    waiting = false
    const fresh = [[], []]
    const add = (seen, name, list) => { if (name && !seen.has(name)) { seen.add(name); list.push(name) } }
    for (const element of document.querySelectorAll('[class], [id]')) {
      element.classList.forEach(name => add(classes, name, fresh[0]))
      add(ids, element.getAttribute('id'), fresh[1])
    }
    if (fresh[0].length || fresh[1].length) report(fresh)
  }
  const soon = () => {
    if (waiting) return
    waiting = true
    setTimeout(look, 300)
  }

  // The colour of the site for our own bar: what the page names, else what is behind its upper edge.
  const showColour = () => {
    const named = [...document.querySelectorAll('meta[name="theme-color" i]')]
      .find(meta => (!meta.media || matchMedia(meta.media).matches) && CSS.supports('color', meta.content))
    const pen = new OffscreenCanvas(1, 1).getContext('2d')
    const read = colour => {
      pen.clearRect(0, 0, 1, 1)
      pen.fillStyle = colour
      pen.fillRect(0, 0, 1, 1)
      const [red, green, blue, opacity] = pen.getImageData(0, 0, 1, 1).data
      return opacity === 255 && [red, green, blue]
    }
    let colour = named && read(named.content)
    for (let box = document.elementFromPoint(innerWidth / 2, 1); box && !colour; box = box.parentElement)
      colour = read(getComputedStyle(box).backgroundColor)
    report(colour || [])
  }
  addEventListener('DOMContentLoaded', showColour)
  addEventListener('load', showColour)
  addEventListener('pageshow', event => { if (event.persisted) showColour() })
  matchMedia('(prefers-color-scheme: dark)').addEventListener('change', showColour)

  addEventListener('DOMContentLoaded', look)
  new MutationObserver(soon).observe(document, { subtree: true, childList: true, attributeFilter: ['class', 'id'] })
})()
