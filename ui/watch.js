// Runs in a page that is loaded only to see whether it changed. Answers with the text of the chosen part, or
// of the whole page, once that has stopped changing; `null` if it is not there.
(async (part, site) => {
  const status = performance.getEntriesByType('navigation')[0]?.responseStatus ?? 0
  // An error or a login on another site is no change.
  if (status >= 400 || location.host !== site) return null
  const read = () => {
    const box = part ? document.querySelector(part) : document.querySelector('main') ?? document.body
    return box?.innerText.replace(/\s+/g, ' ').trim().slice(0, 100000) || null
  }
  let last = null, same = 0
  for (let tries = 0; tries < 20 && same < 3; tries++) {
    await new Promise(done => setTimeout(done, 700))
    const now = read()
    same = now !== null && now === last ? same + 1 : 0
    last = now
  }
  return last
})
