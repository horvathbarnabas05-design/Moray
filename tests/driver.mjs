// Starts a local site and the real browser, and drives it over the DevTools protocol.
import { spawn } from 'node:child_process'
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { createServer } from 'node:http'
import { tmpdir } from 'node:os'
import { join } from 'node:path'

export const sleep = ms => new Promise(done => setTimeout(done, ms))
export const step = name => console.log('ok', name)

export async function until(what, check, seconds = 15) {
  let last
  for (const end = Date.now() + seconds * 1000; Date.now() < end; await sleep(100)) {
    try { if ((last = await check())) return last } catch (error) { last = error }
  }
  throw new Error(`timed out: ${what} (last: ${last})`)
}

export async function serve(answer) {
  const hits = []
  const site = createServer((request, response) => {
    hits.push(request.url)
    response.setHeader('content-type', 'text/html; charset=utf-8')
    answer(request, response)
  })
  await new Promise(done => site.listen(0, '127.0.0.1', done))
  const close = () => { site.close(); site.closeAllConnections() }
  return { base: `http://127.0.0.1:${site.address().port}`, hits, close }
}

export async function connect(target) {
  const socket = new WebSocket(target.webSocketDebuggerUrl)
  await new Promise((done, fail) => { socket.onopen = done; socket.onerror = fail })
  const waiting = new Map()
  let next = 0
  socket.onmessage = ({ data }) => {
    const message = JSON.parse(data)
    waiting.get(message.id)?.(message)
    waiting.delete(message.id)
  }
  const call = (method, params = {}) => new Promise((done, fail) => {
    waiting.set(++next, m => m.error ? fail(new Error(m.error.message)) : done(m.result))
    socket.send(JSON.stringify({ id: next, method, params }))
  })
  const run = async expression => {
    const { result, exceptionDetails } = await call('Runtime.evaluate',
      { expression, awaitPromise: true, returnByValue: true, userGesture: true })
    if (exceptionDetails) throw new Error(exceptionDetails.exception?.description ?? exceptionDetails.text)
    return result.value
  }
  return { call, run, close: () => socket.close() }
}

export async function launch(url, { port, exe = process.argv[2] ?? 'target/debug/hellbender.exe', filters = '', env = {}, profile = mkdtempSync(join(tmpdir(), 'hellbender-test-')) }) {
  if (filters !== null) mkdirSync(join(profile, 'filters'), { recursive: true }) // null: download the real lists
  for (const name of filters === null ? [] : ['easylist', 'easyprivacy', 'hufilter']) // fresh files, so nothing is downloaded
    writeFileSync(join(profile, 'filters', name + '.txt'), '[Adblock Plus 2.0]\n' + filters)
  const browser = spawn(exe, url ? [url] : [], {
    stdio: 'inherit',
    env: {
      ...process.env,
      HELLBENDER_DATA: profile,
      WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port}`,
      ...env,
    },
  })
  const exited = new Promise(done => browser.once('exit', done))
  const targets = async () =>
    (await (await fetch(`http://127.0.0.1:${port}/json`)).json()).filter(t => t.type === 'page')
  const stop = async (keepProfile = false) => {
    browser.kill()
    await sleep(1000) // WebView2 lets go of the profile a moment after exit
    if (keepProfile) return
    try { rmSync(profile, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 }) } catch {}
  }
  try {
    const strip = await until('tab strip', async () =>
      (await targets()).find(t => t.title === 'Hellbender UI'))
    return { ui: await connect(strip), targets, connect, exited, stop, profile, pid: browser.pid }
  } catch (error) {
    await stop()
    throw error
  }
}
