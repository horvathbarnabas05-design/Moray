// Runs in every page: reports which classes and ids are on it, so that Rust can hide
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
  addEventListener('DOMContentLoaded', look)
  new MutationObserver(soon).observe(document, { subtree: true, childList: true, attributeFilter: ['class', 'id'] })
})()
