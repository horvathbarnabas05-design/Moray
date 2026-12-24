// Runs in every page: remembers where the user typed, so that an unsent form or
// draft is never thrown away with its tab. Search boxes do not count.
{
  const typed = new Set
  addEventListener('input', event => { if (event.isTrusted) typed.add(event.composedPath()[0]) }, true)
  const search = 'input[type=search], [role=searchbox], [role=combobox], [role=search] *'
  Object.defineProperty(window, '__hellbenderTyped', { value: () => {
    for (const field of typed) if (!field.isConnected) typed.delete(field)
    // Frames of other sites cannot be asked, so having clicked into one counts.
    return document.activeElement?.tagName === 'IFRAME'
      || [...typed].some(field => !field.closest(search) && (field.value ?? field.textContent))
  } })
}
