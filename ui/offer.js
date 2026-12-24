// Runs in every page: after a login form was sent, tells Rust what was in it, so that the
// browser can offer to save it. Rust puts `login.js` in its place below.
(() => {
  if (window !== top || !window.chrome?.webview) return
  const report = chrome.webview.postMessage.bind(chrome.webview)
  const read = LOGIN
  let login, timer
  const tell = () => {
    clearInterval(timer)
    if (login) report({ login })
    login = null
  }
  const sent = () => {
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
  addEventListener('keydown', event => { if (event.key === 'Enter' && event.target.type === 'password') sent() }, true)
  addEventListener('click', event => { if (event.target.closest?.('button, [role=button], input[type=submit]')) sent() }, true)
  navigation.addEventListener('navigate', tell) // on pagehide it is too late to say anything
})()
