// Runs in every page: a pull down with the touchpad that begins at the top of the page loads it again.
// ponytail: the engine does not tell when the fingers leave the touchpad, so a short rest counts as letting go
if (window === top) {
  const FAR = 320, REST = 160
  let pulled = 0, last = 0, allowed = false, timer = 0, circle = null
  // Something under the mouse that can still scroll up, or a page that handles the end of scrolling itself.
  const isTaken = path => path.some(box => box instanceof Element && (box === document.scrollingElement
    ? box.scrollTop > 0 : box.scrollTop > 0 && /auto|scroll/.test(getComputedStyle(box).overflowY)))
    || [document.documentElement, document.body].some(box => box && getComputedStyle(box).overscrollBehaviorY !== 'auto')
  const make = (name, attributes) => {
    const part = document.createElementNS('http://www.w3.org/2000/svg', name)
    for (const key in attributes) part.setAttribute(key, attributes[key])
    return part
  }
  const show = () => {
    if (!circle) {
      circle = document.createElement('div')
      Object.assign(circle.style, { all: 'initial', position: 'fixed', zIndex: 2147483647, top: '-44px', left: 'calc(50% - 20px)', width: '40px', height: '40px',
        borderRadius: '50%', background: '#17151f', boxShadow: '0 1px 6px rgb(0 0 0 / .45)', pointerEvents: 'none' })
      const arrow = make('svg', { viewBox: '0 0 24 24', fill: 'none', stroke: '#eae8f0', 'stroke-width': 2, 'stroke-linecap': 'round', 'stroke-linejoin': 'round' })
      arrow.append(make('path', { d: 'M19 12a7 7 0 1 1-2-4.9M17 3v4.2h-4.2' }))
      Object.assign(arrow.style, { display: 'block', width: '20px', height: '20px', margin: '10px' })
      circle.attachShadow({ mode: 'closed' }).append(arrow)
      document.documentElement.append(circle)
    }
    const share = Math.min(1, pulled / FAR)
    circle.style.transform = `translateY(${share * 68}px) rotate(${share * 300}deg)`
    circle.style.opacity = 0.35 + share * 0.65
    circle.style.background = share === 1 ? '#5a24cf' : '#17151f'
  }
  const end = () => {
    const far = pulled >= FAR
    pulled = 0
    allowed = false
    if (far) return location.reload()
    circle?.remove()
    circle = null
  }
  addEventListener('wheel', event => {
    const fresh = event.timeStamp - last > REST
    last = event.timeStamp
    // The wheel of a mouse turns in whole, large steps; there one easily goes on too far.
    const isTouch = event.wheelDeltaY % 120 !== 0 || Math.abs(event.deltaY) < 20
    if (fresh) allowed = event.isTrusted && event.deltaY < 0 && isTouch && !window.__morayTyped?.() && !isTaken(event.composedPath())
    if (!allowed || !event.isTrusted) return
    if (event.defaultPrevented || event.ctrlKey || Math.abs(event.deltaX) > Math.abs(event.deltaY)) pulled = 0
    else pulled = Math.max(0, pulled - event.deltaY)
    clearTimeout(timer)
    timer = setTimeout(end, REST)
    if (pulled > 24 || circle) show()
  }, { passive: true })
}
