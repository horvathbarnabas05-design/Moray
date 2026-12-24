// Runs in a loaded page: which classes and ids could an ad rule match?
(() => {
  const classes = new Set, ids = new Set
  for (const element of document.querySelectorAll('[class], [id]')) {
    element.classList.forEach(name => classes.add(name))
    ids.add(element.getAttribute('id') ?? '')
  }
  return [[...classes], [...ids]]
})()
