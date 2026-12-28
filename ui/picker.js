// Runs when the user wants to hide something: the next click names an element, and its
// selector goes to Rust. An empty answer means the user changed their mind.
(() => {
  window.__morayPick?.()
  const cover = document.createElement('div'), frame = document.createElement('div')
  Object.assign(cover.style, { all: 'initial', position: 'fixed', inset: 0, width: '100vw', height: '100vh',
    zIndex: 2147483647, cursor: 'crosshair', touchAction: 'none' })
  Object.assign(frame.style, { position: 'fixed', boxSizing: 'border-box', border: '3px solid #f2b33d',
    background: 'rgb(242 179 61 / .25)', borderRadius: '4px', pointerEvents: 'none', display: 'none' })
  cover.append(frame)
  let target = null
  const area = element => { const box = element.getBoundingClientRect(); return box.width * box.height }
  const alike = (a, b) => area(a) > area(b) * .9 && area(a) < area(b) * 1.1
  const aim = event => {
    target = document.elementsFromPoint(event.clientX, event.clientY).find(found => found !== cover) ?? null
    // An advert is often a box in a box in a box: take the outermost one of the same size.
    while (target?.parentElement && alike(target.parentElement, target)) target = target.parentElement
    if (!target || target === document.body || target === document.documentElement || target.contains(document.body)) target = null
    frame.style.display = target ? 'block' : 'none'
    if (!target) return
    const { left, top, width, height } = target.getBoundingClientRect()
    Object.assign(frame.style, { left: left + 'px', top: top + 'px', width: width + 'px', height: height + 'px' })
  }
  const only = selector => document.querySelectorAll(selector).length === 1
  // ponytail: a site that renames its classes on every visit defeats this; the user can then hide the thing again.
  const selector = element => {
    const path = []
    for (let at = element; at && at !== document.documentElement; at = at.parentElement) {
      const tag = CSS.escape(at.localName), rest = path.length ? ' > ' + path.join(' > ') : ''
      const id = at.id && '#' + CSS.escape(at.id), names = tag + [...at.classList].map(name => '.' + CSS.escape(name)).join('')
      for (const short of [id, names !== tag && names]) if (short && only(short + rest)) return short + rest
      const same = [...at.parentElement.children].filter(other => other.localName === at.localName)
      path.unshift(same.length > 1 ? `${tag}:nth-of-type(${same.indexOf(at) + 1})` : tag)
    }
    return path.join(' > ')
  }
  // Sites show all their windows in the same frame, so a rule for one would hide the login too.
  // What the window holds tells it from the others.
  // ponytail: a window without a single name inside is still hidden together with its likes.
  const DIALOG = 'dialog, [role=dialog], [role=alertdialog], [aria-modal=true]'
  const contents = element => {
    if (!element.closest(DIALOG) && !element.querySelector(DIALOG)) return ''
    const marks = new Set
    for (const inside of element.querySelectorAll('*')) for (const name of ['aria-label', 'name', 'data-a-target', 'data-testid']) {
      const value = inside.getAttribute(name)
      if (value && value.length < 60 && !/[{}\d\n]/.test(value)) marks.add(`:has([${name}=${JSON.stringify(value)}])`)
    }
    return [...marks].slice(0, 8).join('')
  }
  const stop = () => {
    cover.remove()
    removeEventListener('keydown', key, true)
    delete window.__morayPick
  }
  const finish = answer => { stop(); chrome.webview.postMessage(answer) }
  const key = event => {
    if (event.key !== 'Escape') return
    event.preventDefault()
    event.stopImmediatePropagation()
    finish('')
  }
  cover.onpointermove = aim
  // Not on click: cookie banners swallow the clicks outside them. The cover stays until the
  // click that follows is over, so that it does not reach the page.
  cover.onpointerup = event => {
    if (event.button !== 0) return
    aim(event)
    if (target) setTimeout(finish, 0, selector(target) + contents(target))
  }
  addEventListener('keydown', key, true)
  Object.defineProperty(window, '__morayPick', { value: stop, configurable: true })
  ;(document.querySelector('dialog:modal') ?? document.documentElement).append(cover)
})()
