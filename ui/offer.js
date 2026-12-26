// Runs in every page. Tells Rust that there is a login form, so that the browser can offer what is
// saved; and after it was sent, what was in it, so that the browser can offer to save that. Rust puts `login.js` in its place below.
// Frames count too. One without an origin of its own (sandboxed) still has the address of its site, and must never
// get that site's login. Only here, before any script of the page, can that be told for certain, and KEY is the proof.
(() => {
  'use strict'
  if (!window.chrome?.webview) return
  const framed = window !== top, key = KEY
  if (framed && origin !== location.origin) return
  const post = chrome.webview.postMessage.bind(chrome.webview)
  const report = said => post(framed ? { ...said, key } : said)
  const read = LOGIN
  let login, timer
  const tell = () => {
    clearInterval(timer)
    if (login) report({ login })
    login = null
  }
  const sent = event => {
    if (framed && !event.isTrusted) return // an ad could go on asking
    const field = [...document.querySelectorAll('input[type=password]')].find(input => input.getClientRects().length)
    const found = field && read(location.origin, null)
    if (!found) return
    login = found
    clearInterval(timer)
    // A form that stays was most likely refused; one that goes away, or a new page, means success.
    let left = 60
    timer = setInterval(() => {
      if (!field.isConnected || !field.getClientRects().length) return tell()
      if (!--left) { clearInterval(timer); login = null }
    }, 500)
  }
  addEventListener('submit', sent, true)
  addEventListener('keydown', event => { if (event.key === 'Enter' && event.target.type === 'password') sent(event) }, true)
  addEventListener('click', event => { if (event.target.closest?.('button, [role=button], input[type=submit]')) sent(event) }, true)
  // Once for each address: who closes the bar does not want it back.
  let asked
  const visible = input => input.getClientRects().length > 0
  const look = field => {
    if (asked === location.pathname || field.localName !== 'input' || !visible(field)) return
    const about = [field.autocomplete, field.name, field.id].join()
    const wanted = field.type === 'password' ? field.autocomplete !== 'new-password'
      : ['text', 'email', 'tel'].includes(field.type) && (/user|login|identifier/i.test(about)
        || field.type === 'email' && /log-?in|sign-?in|auth|account|belep|bejelentkez/i.test(location.host + location.pathname))
    if (!wanted) return
    asked = location.pathname
    report({ form: true })
  }
  // Forms that a script adds later are noticed when the user clicks into them.
  addEventListener('focusin', event => look(event.target), true)
  for (const ready of ['DOMContentLoaded', 'load'])
    addEventListener(ready, () => document.querySelectorAll('input[type=password]').forEach(look))
  navigation.addEventListener('navigate', tell) // on pagehide it is too late to say anything
})()
