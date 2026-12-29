// The editor's own reckoning, without a browser or the engine: node tests/unit.mjs.
// The player is given an audio thread that only takes down what it is sent. Playing begins when the audio
// thread has every sound of the song, and not before, wherever they are still on their way; it goes on
// without those that cannot be had; and a sound that comes while the song plays does not stop it. It stops when
// the song is over and nothing more is to come, as an export does: a recording with a silence in it and an echo
// are waited for. A song that takes the place of another does not go on playing where that one was.
// An export says what of the song is not in its file.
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
  const playing = async (sounds, read = async () => new Uint8Array(32), tail = { rings: 0, echo: 0 }) => {
    const player = new Player('http://127.0.0.1/')
    player.prepare(RATE)
    await settled()
    player.load(new Uint8Array(4), time, ['lead'], 4 * QUARTER, async () => tail)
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

  // The song is over after two seconds. The audio thread says every 20 ms where it is and how loud.
  /** At which second the player stops, when what is heard after the end is what `loud` says of a second. */
  const stops = async (loud, tail) => {
    const player = await playing([], undefined, tail)
    player.play()
    const { jump } = thread.sent.findLast((message) => message.jump)
    for (let at = 0; at < 60; at += 0.02) {
      thread.says({ position: at * RATE, at, jump, peaks: new Float32Array([0, loud(at) ? 0.5 : 0]) })
      await null
      await null
      await null
      if (!player.state.get().playing) return Math.round(at * 10) / 10
    }
    return null
  }
  same('a song is over half a second after its last sound', await stops((at) => at < 3), 3.5)
  same('a recording is played to its end, also one with a silence in it', await stops((at) => at < 2.5 || (at > 9 && at < 10), { rings: 10 * RATE, echo: 0 }), 10.5)
  same('the next echo is waited for', await stops((at) => at < 2 || (at > 3.4 && at < 3.6), { rings: 0, echo: 1.5 * RATE }), 5.6)
  same('no longer than an export waits', await stops(() => true), 32)
  {
    const player = await playing([])
    player.setLoop({ start: 0, end: 4 * QUARTER })
    player.play()
    const { jump } = thread.sent.findLast((message) => message.jump)
    for (let at = 0; at < 2; at += 0.02) thread.says({ position: at * RATE, at, jump, peaks: new Float32Array(2) })
    step('a loop goes on through a silence', player.state.get().playing)
  }

  // Another song takes the place of the one that plays.
  {
    const player = await playing([sound(1)])
    player.setLoop({ start: QUARTER, end: 2 * QUARTER })
    player.seek(QUARTER)
    player.play()
    const release = player.press('lead', 60)
    const old = later()
    player.expect(old.promise)
    step('a song plays in a loop, and a key is held', thread.plays && player.beat() === QUARTER)
    const before = thread.sent.length
    player.reset()
    const { playing: plays, loop, looping } = player.state.get()
    same('closed, it is silent, at its start and without a loop', [plays, thread.plays, loop, looping, player.beat()], [false, false, null, false, 0])
    const told = thread.sent.slice(before)
    same('the audio thread is told so', [told.filter(({ off }) => off).length, told.findLast(({ loop }) => loop)?.loop, told.findLast(({ jump }) => jump)?.seek, told.filter(({ forget }) => forget).length], [1, [0, 0], 0, 1])
    release()
    same('a key let go of after it was the last song\'s', thread.sent.filter(({ off }) => off).length, 1)

    player.play()
    await settled()
    step('a song that is not there yet is waited for', !thread.plays)
    player.pause()
    player.load(new Uint8Array(4), time, ['lead'], 4 * QUARTER, async () => ({ rings: 0, echo: 0 }))
    player.setSounds([], async () => new Uint8Array(32))
    await settled()
    step('the next one does not play by itself', !thread.plays && !player.state.get().playing)
    player.play()
    step('nor does it wait for what was on its way to the last one', thread.plays)
    old.resolve(true)
  }

  // An export of sound comes with a word on what is not in the file.
  {
    const [{ exportOptions }, { toast }] = await Promise.all([server.ssrLoadModule('/src/exports.ts'), import('@kition/base/editor')])
    const { RECORDINGS } = await server.ssrLoadModule('/src/strings/recordings.ts')
    const told = []
    toast.warning = (words) => told.push(words)
    const t = (key, values = {}) => (RECORDINGS.en[key] ?? key).replace(/{(\w+)}/g, (_, name) => values[name])
    /** What a person is told of an export whose last step answers `last`. */
    const said = async (last) => {
      const reports = [{ finished: false, progress: 0.5, outputs: [], over: 0, cut: false }, { finished: true, progress: 1, outputs: [], ...last }]
      const doc = { invoke: async (method) => (method === 'exportStart' ? 1 : method === 'exportStep' ? JSON.stringify(reports.shift()) : '[]') }
      told.length = 0
      await exportOptions(t).run({ format: 'wav' }, { signal: new AbortController().signal, progress: () => undefined, editor: { session: { doc } } })
      return [...told]
    }
    same('a file with all of the song in it needs no word', await said({ over: 0, cut: false }), [])
    const [loud, cut, ...more] = await said({ over: 3, cut: true })
    step('a song too loud for its file and one that sounds on are told of', loud?.includes('3.0 dB too loud') && cut?.includes('30 seconds after the end') && !more.length, `${loud} ${cut}`)
  }
} catch (error) {
  step('ran to its end', false, error.stack)
} finally {
  await server.close()
}
console.log(failures ? `${failures} failed` : 'all passed')
process.exit(failures ? 1 : 0)
