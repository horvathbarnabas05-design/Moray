// Runs once in a page that was let go and loads again: back to where the user was, unless they move first.
// ponytail: only the page itself; a site that scrolls a box of its own starts at that box's top
target => {
  const stop = () => { clearInterval(timer); for (const kind of kinds) removeEventListener(kind, stop, true) }
  const kinds = ['wheel', 'touchstart', 'pointerdown', 'keydown']
  const end = Date.now() + 10000
  // The page grows while it loads, and may be cut short again by a late style sheet.
  const timer = setInterval(() => {
    if (!document.body) return
    if (Math.abs(scrollY - target) > 1) scrollTo({ top: target, behavior: 'instant' })
    else if (document.readyState === 'complete') stop()
    if (Date.now() > end) stop()
  }, 50)
  for (const kind of kinds) addEventListener(kind, stop, true)
}
