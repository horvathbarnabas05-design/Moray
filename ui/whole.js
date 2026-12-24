// Scrolls through the page once, so that pictures which load late are there too, and tells its size.
(async () => {
  const page = document.scrollingElement, { scrollX, scrollY } = window
  const wait = time => new Promise(done => setTimeout(done, time))
  const height = Math.min(page.scrollHeight, Math.floor(LIMIT / devicePixelRatio))
  for (let top = 0; top < height; top += innerHeight) {
    scrollTo({ top, behavior: 'instant' })
    await wait(80)
  }
  await Promise.race([wait(1500), Promise.all([...document.images].map(image => image.decode().catch(() => {})))])
  scrollTo({ left: scrollX, top: scrollY, behavior: 'instant' })
  return { width: page.clientWidth, height, cut: height < page.scrollHeight }
})()
