// What the page says about itself as an app: { name, start, icon }. All of it is only a proposal.
(async () => {
  const text = value => typeof value === 'string' ? value.trim() : ''
  const link = document.querySelector('link[rel~="manifest" i]')
  let manifest = {}
  try {
    manifest = await (await fetch(link.href, { signal: AbortSignal.timeout(3000),
      credentials: link.crossOrigin === 'use-credentials' ? 'include' : 'same-origin' })).json() ?? {}
  } catch {} // most sites have none
  const address = (path, from) => { try { return new URL(path, from).href } catch { return '' } }
  const size = icon => icon.sizes === 'any' ? 512 : parseInt(icon.sizes) || 0
  const icons = (Array.isArray(manifest.icons) ? manifest.icons : [])
    .filter(icon => icon && !/monochrome/.test(icon.purpose) && size(icon) <= 1024)
    .sort((a, b) => /maskable/.test(a.purpose) - /maskable/.test(b.purpose) || size(b) - size(a))
    .map(icon => address(icon.src, link.href))
  const draw = async src => {
    const picture = Object.assign(new Image, { crossOrigin: 'anonymous', src })
    await Promise.race([picture.decode(), new Promise((_, fail) => setTimeout(fail, 1500))])
    const canvas = Object.assign(document.createElement('canvas'), { width: 256, height: 256 })
    const scale = 256 / Math.max(picture.width, picture.height)
    const [width, height] = [picture.width * scale, picture.height * scale]
    canvas.getContext('2d').drawImage(picture, (256 - width) / 2, (256 - height) / 2, width, height)
    return canvas.toDataURL()
  }
  let icon = ''
  for (const src of [...icons.slice(0, 2), document.querySelector('link[rel~="apple-touch-icon" i]')?.href].filter(Boolean))
    try { icon ||= await draw(src) } catch {} // not there, or the site keeps it to itself
  return { icon, start: text(manifest.start_url) && address(manifest.start_url, link.href),
    name: text(manifest.short_name) || text(manifest.name) || text(document.querySelector('meta[property="og:site_name"]')?.content) }
})()
