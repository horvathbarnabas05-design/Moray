// Runs inside a web page, only after a click on our own password bar.
// ponytail: one document only, the page or a frame directly in it; forms in shadow roots or deeper frames are not found.
(origin, fill) => {
  if (location.origin !== origin) return null // the page changed since the click
  const inputs = [...document.querySelectorAll('input')]
    .filter(input => input.getClientRects().length && !input.disabled && !input.readOnly)
  const at = inputs.findIndex(input => input.type === 'password')
  const password = inputs[at]
  const texts = (password ? inputs.slice(0, at) : inputs)
    .filter(input => ['text', 'email', 'tel'].includes(input.type))
  const username = password ? texts.pop() : texts.find(input =>
    /user|mail|login|identifier/i.test([input.autocomplete, input.type, input.name, input.id].join()))
  if (!fill) return password?.value ? [username?.value ?? '', password.value] : null

  const set = (input, value) => {
    if (!input) return
    // The native setter plus events, or React and friends ignore the change.
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(input, value)
    for (const type of ['input', 'change']) input.dispatchEvent(new Event(type, { bubbles: true }))
  }
  if (fill[0]) set(username, fill[0])
  set(password, fill[1])
  return Boolean(username || password)
}
