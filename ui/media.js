// Runs in every page: lets our own bar pause, resume and step what plays here. It does nothing until asked.
{
  const actions = new Map, session = navigator.mediaSession
  // Sites tell the engine how to step, but the engine tells nobody.
  if (session) {
    const set = MediaSession.prototype.setActionHandler
    MediaSession.prototype.setActionHandler = { setActionHandler(action, handler) {
      set.call(this, action, handler)
      handler ? actions.set(action, handler) : actions.delete(action)
    } }.setActionHandler
  }
  let paused = [], ours = false
  const step = action => { actions.get(action)?.({ action }); return actions.has(action) }
  const act = what => {
    if (what === 'pause') {
      ours = true
      paused = [...document.querySelectorAll('video, audio')].filter(media => !media.paused && !media.muted)
      if (paused.length) paused.forEach(media => media.pause())
      else step('pause')
    } else if (what === 'play') {
      if (paused.length) paused.forEach(media => media.play())
      else if (ours) step('play')
      ours = false
      paused = []
    }
  }
  if (window === top) Object.defineProperty(window, '__morayMedia', { value: what => {
    if (what === 'nexttrack' || what === 'previoustrack') step(what)
    else if (what) {
      act(what)
      // What plays may be in a frame of another site.
      if (!paused.length && !actions.size) for (let i = 0; i < frames.length; i++) frames[i].postMessage({ morayMedia: what }, '*')
    }
    const { title, artist } = session?.metadata ?? {}
    return { title: [artist, title].filter(Boolean).join(' – ').slice(0, 200), next: actions.has('nexttrack'), previous: actions.has('previoustrack') }
  } })
  // A page could send this too, but it only pauses, or resumes what was paused this way.
  else addEventListener('message', event => {
    const what = event.source === parent && event.data?.morayMedia
    if (!what) return
    event.stopImmediatePropagation()
    act(what)
    for (let i = 0; i < frames.length; i++) frames[i].postMessage({ morayMedia: what }, '*')
  })
}
