// Runs on YouTube before the page's own code. The player learns which ads to show
// from the same JSON as the video itself, so no address can be blocked: take the
// ads out of the data instead.
(() => {
  const ADS = ['adPlacements', 'adSlots', 'playerAds', 'adBreakHeartbeatParams']
  const clean = data => {
    for (const part of [data, data?.playerResponse, ...(Array.isArray(data) ? data.map(item => item?.playerResponse) : [])])
      if (part && typeof part === 'object') for (const name of ADS) if (name in part) delete part[name]
    return data
  }

  const parse = JSON.parse
  JSON.parse = new Proxy(parse, { apply: (target, self, args) => clean(Reflect.apply(target, self, args)) })
  Response.prototype.json = new Proxy(Response.prototype.json, {
    apply: (target, self, args) => Reflect.apply(target, self, args).then(clean),
  })
  let first // the first video's data is written into the page as a script
  Object.defineProperty(window, 'ytInitialPlayerResponse', {
    configurable: true,
    get: () => first,
    set: data => { first = clean(data) },
  })
})()
