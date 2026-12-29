// The editor's own reckoning, without a browser or the engine: node tests/unit.mjs.
// The player is given an audio thread that only takes down what it is sent. Playing begins when the audio
// thread has every sound of the song, and not before, wherever they are still on their way; it goes on
// without those that cannot be had; and a sound that comes while the song plays does not stop it.
import { readFileSync } from 'node:fs'
import { createServer } from 'vite'

const manifest = JSON.parse(readFileSync(new URL('../../kit.json', import.meta.url), 'utf8'))
let failures = 0
const step = (name, ok, detail = '') => {
  if (!ok) failures += 1
  console.log(`${ok ? 'PASS' : 'FAIL'} ${manifest.id} ${name}${detail ? ` - ${detail}` : ''}`)
}
const same = (name, now, wanted) => step(name, JSON.stringify(now) === JSON.stringify(wanted), `${JSON.stringify(now)}${JSON.stringify(now) === JSON.stringify(wanted) ? '' : `, not ${JSON.stringify(wanted)}`}`)
/** Lets everything that is ready to go on do so. */
const settled = () => new Promise((done) => setTimeout(done, 5))

const RATE = 48_000
/** The audio thread of the last player made. */
let thread = null
class AudioWorkletNode {
  constructor() {
    this.sent = []
    this.port = { onmessage: null, postMessage: (message) => this.sent.push(message) }
    thread = this
  }
  connect() {}
  disconnect() {}
  /** What it says of itself: where the song is and how loud. */
  says(data) {
    this.port.onmessage({ data })
  }
  /** Whether it plays, by the last it was told. */
  get plays() {
    return this.sent.findLast((message) => message.play !== undefined)?.play === true
  }
  /** The sounds it has whole before it is told to play. */
  get sounds() {
    const begun = this.sent.findIndex((message) => message.play === true)
    const before = begun < 0 ? this.sent : this.sent.slice(0, begun)
    return before.filter((message) => message.whole).length
  }
}
class AudioContext {
  currentTime = 0
  audioWorklet = { addModule: async () => undefined }
  destination = {}
  async resume() {}
  async close() {}
}
Object.assign(globalThis, {
  AudioContext,
  AudioWorkletNode,
  fetch: async () => ({ ok: true, arrayBuffer: async () => new ArrayBuffer(8) }),
  requestAnimationFrame: () => 1,
  cancelAnimationFrame: () => undefined,
})

const server = await createServer({ root: new URL('..', import.meta.url).pathname, configFile: new URL('../vite.config.ts', import.meta.url).pathname, server: { middlewareMode: true, ws: false }, appType: 'custom', logLevel: 'error' })
try {
  const [{ Player }, { SongTime }] = await Promise.all(['/src/player/player.ts', '/src/song/time.ts'].map((path) => server.ssrLoadModule(path)))
  const QUARTER = 10_080
  const time = new SongTime([[0, 120_000]], [{ start: 0, numerator: 4, denominator: 4 }])
  const sound = (key) => ({ key: [key, 0], frames: 4, instrument: 'piano' })
  /** Something whose end the test decides on. */
  const later = () => {
    const held = {}
    held.promise = new Promise((resolve, reject) => Object.assign(held, { resolve, reject }))
    return held
  }
  /** A player with a song of four quarter notes, two seconds, that plays `sounds`. */
  const playing = async (sounds, read = async () => new Uint8Array(32)) => {
    const player = new Player('http://127.0.0.1/')
    player.prepare(RATE)
    await settled()
    player.load(new Uint8Array(4), time, ['lead'], 4 * QUARTER)
    player.setSounds(sounds, read)
    await settled()
    return player
  }

  {
    const player = await playing([])
    player.play()
    step('a song without sounds plays at once', thread.plays)
    player.pause()
    step('and stops', !thread.plays && !player.state.get().playing)
  }
  {
    // The recordings of a piano are fetched, then the song is told of them, then they are sent.
    const player = await playing([])
    const fetched = later()
    player.expect(fetched.promise)
    player.play()
    await settled()
    step('playing waits for recordings that are being fetched', !thread.plays && player.state.get().playing)
    same('at the place it was to start from', player.beat(), 0)
    fetched.resolve(true)
    await settled()
    step('and until the song is told of them', !thread.plays)
    const part = later()
    player.setSounds([sound(1)], () => part.promise)
    await settled()
    step('and until the audio thread has them', !thread.plays)
    part.resolve(new Uint8Array(32))
    await settled()
    step('then it plays, with them', thread.plays && thread.sounds === 1, `${thread.sounds} whole`)

    // Another comes while it plays.
    const more = later()
    player.expect(more.promise)
    await settled()
    step('what comes while it plays does not stop it', thread.plays && !thread.sent.some((message) => message.play === false && thread.sent.indexOf(message) > thread.sent.findIndex(({ play }) => play === true)))
  }
  {
    const player = await playing([])
    const lost = later()
    player.expect(lost.promise)
    player.play()
    lost.reject(new Error('no network'))
    await settled()
    step('what cannot be fetched is not waited for', thread.plays)
  }
  {
    const player = await playing([sound(1)], async () => {
      throw new Error('gone')
    })
    player.play()
    await settled()
    step('nor what cannot be read', thread.plays)
  }
  {
    const player = await playing([])
    const slow = later()
    player.expect(slow.promise)
    player.play()
    player.pause()
    slow.resolve(false)
    await settled()
    step('what was stopped meanwhile does not begin', !thread.plays && !player.state.get().playing)
  }
} catch (error) {
  step('ran to its end', false, error.stack)
} finally {
  await server.close()
}
console.log(failures ? `${failures} failed` : 'all passed')
process.exit(failures ? 1 : 0)
