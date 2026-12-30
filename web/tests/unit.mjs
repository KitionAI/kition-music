// The editor's own reckoning, without a browser or the engine: node tests/unit.mjs.
// The player is given an audio thread that only takes down what it is sent. Playing begins when the audio
// thread has every sound of the song, and not before, wherever they are still on their way; it goes on
// without those that cannot be had; and a sound that comes while the song plays does not stop it. It stops when
// the song is over and nothing more is to come, as an export does: a recording with a silence in it and an echo
// are waited for. A song that takes the place of another does not go on playing where that one was.
// A MIDI file goes into the song it was asked for in, or nowhere.
// An export says what of the song is not in its file. A file an agent gives is the host's to keep. A bar number
// and an arrangement take no longer than what can be seen of them.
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
    player.came()
    fetched.resolve()
    await settled()
    step('and until the song is told of them', !thread.plays)
    player.setSounds([], async () => new Uint8Array(32), player.arrivals - 1)
    await settled()
    step('by a look that was not before they came', !thread.plays)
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
    slow.resolve()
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
    old.resolve()
  }
  {
    const player = await playing([])
    player.expect(later().promise)
    player.play()
    await settled()
    const before = thread.sent.length
    player.reset()
    await settled()
    step('what was to play when its song was closed is not begun', !thread.sent.slice(before).some(({ play }) => play === true) && !player.state.get().playing)
  }

  // The recordings of instruments, each a file that is fetched: what a song waits for is what it plays now.
  {
    const { bringInstruments, expectInstruments } = await server.ssrLoadModule('/src/player/instruments.ts')
    const [before, timeout] = [globalThis.fetch, AbortSignal.timeout]
    const limits = []
    globalThis.document = { baseURI: 'http://127.0.0.1/' }
    /** The fetches of each instrument that are under way, by its kind; one that is given up fails. */
    const under = new Map()
    globalThis.fetch = (url, { signal } = {}) => {
      const [kind, end] = url.pathname.split('/').at(-1).split('.')
      if (end === 'wasm') return before(url)
      if (end === 'json') return Promise.resolve({ ok: true, text: async () => '[]' })
      const file = later()
      signal?.addEventListener('abort', () => file.reject(signal.reason))
      under.set(kind, file)
      return file.promise
    }
    AbortSignal.timeout = (after) => {
      const limit = new AbortController()
      limits.push([after, limit])
      return limit.signal
    }
    /** An engine whose song plays `kinds`, of which it has none. */
    const engineOf = (...kinds) => {
      const has = []
      return { has, kinds, invoke: async (method, kind) => (method === 'missingInstruments' ? JSON.stringify(kinds.filter((one) => !has.includes(one))) : void has.push(kind)) }
    }
    const arrives = (kind) => under.get(kind).resolve({ ok: true, arrayBuffer: async () => new ArrayBuffer(8) })
    const outcome = (brought) => brought.then(() => 'all', (error) => error.message)

    let player = await playing([])
    let engine = engineOf('piano')
    let { letGo } = expectInstruments(engine, player, () => undefined)
    player.play()
    await settled()
    step('a song waits for the recordings of its piano', !thread.plays)
    // Another change of the song that still plays it.
    letGo()
    letGo = expectInstruments(engine, player, () => undefined).letGo
    await settled()
    step('also after an edit that leaves it there', !thread.plays)
    letGo()
    expectInstruments(engineOf(), player, () => undefined)
    await settled()
    step('and not when it plays it no more', thread.plays)

    player = await playing([])
    engine = engineOf('guitar', 'flute')
    let came = 0
    const both = expectInstruments(engine, player, () => (came += 1))
    player.play()
    await settled()
    under.get('guitar').reject(new Error('no network'))
    await settled()
    step('one that cannot be had does not end the wait for another', !thread.plays)
    arrives('flute')
    same('which is told of when it is there', [await outcome(both.brought), came, engine.has], ['no network', 1, ['flute']])
    await settled()
    step('and is waited for until the song is told of it', !thread.plays)
    player.setSounds([], async () => new Uint8Array(32))
    step('then it plays', thread.plays)

    player = await playing([])
    engine = engineOf('fiddle', 'zither')
    came = 0
    const slow = expectInstruments(engine, player, () => (came += 1))
    player.play()
    await settled()
    arrives('zither')
    await settled()
    same('one that is there is told of while another stalls', [came, engine.has, thread.plays], [1, ['zither'], false])
    player.setSounds([], async () => new Uint8Array(32))
    step('no fetch is without a limit', limits.length > 0 && limits.every(([after]) => after <= 60_000))
    for (const [, limit] of limits) limit.abort(new Error('too slow'))
    same('one that stalls is given up', await outcome(slow.brought), 'too slow')
    await settled()
    step('and the song plays without it', thread.plays)
    const lost = outcome(bringInstruments(engine))
    await settled()
    under.get('fiddle').reject(new Error('no network'))
    same('an export is refused without it', await lost, 'no network')
    Object.assign(globalThis, { fetch: before })
    AbortSignal.timeout = timeout
    delete globalThis.document
  }

  // The audio thread, over a module that has a score ready some blocks after it was sent and sounds as its number.
  {
    let made
    const Processor = class {
      port = { postMessage: () => undefined }
    }
    const memory = { buffer: new ArrayBuffer(4_096) }
    let [now, next, on] = [0, null, false]
    const exports = {
      memory,
      music_input: () => 0,
      music_load: () => {
        const [voice, blocks] = new Uint8Array(memory.buffer)
        if (voice) next = { voice, blocks }
        return voice ? 0 : -1
      },
      music_play: (plays) => void (on = plays === 1),
      music_seek: () => undefined,
      music_process: () => {
        if (next && next.blocks-- <= 0) [now, next] = [next.voice, null]
        new Float32Array(memory.buffer, 2_048, 256).fill(on ? now : 0)
        return 2_048
      },
      music_is_replacing: () => (next ? 1 : 0),
      music_strips: () => 0,
      music_peaks: () => 0,
      music_position: () => 0,
    }
    const WebAssembly = { Module: class {}, Instance: class { exports = exports } }
    new Function('AudioWorkletProcessor', 'registerProcessor', 'WebAssembly', 'sampleRate', 'currentTime', readFileSync(new URL('../public/player/worklet.js', import.meta.url), 'utf8'))(Processor, (_, of) => (made = of), WebAssembly, RATE, 0)
    const audio = new made({ processorOptions: { bytes: null } })
    const says = (...messages) => messages.forEach((data) => audio.port.onmessage({ data }))
    const plan = (voice, blocks) => ({ plan: Uint8Array.of(voice, blocks).buffer, id: 1 })
    /** What is heard in the next blocks. */
    const hears = (blocks) =>
      Array.from({ length: blocks }, () => {
        const [left, right] = [new Float32Array(128), new Float32Array(128)]
        audio.process([], [[left, right]])
        return left[0]
      })
    says(plan(1, 0))
    hears(1)
    says({ play: true })
    same('a song plays', hears(2), [1, 1])
    says(plan(2, 2))
    same('and goes on while it is edited', hears(4), [1, 1, 2, 2])
    const closes = [{ play: false, seek: 0, jump: 1 }, { gone: true }]
    says(...closes, plan(3, 3), { play: true })
    same('nothing of a closed one is heard before the next', hears(6), [0, 0, 0, 0, 3, 3])
    says(...closes, plan(4, 3), { play: true }, { play: false })
    same('which does not play when it was stopped meanwhile', hears(6), [0, 0, 0, 0, 0, 0])
    says(...closes, plan(0, 0), { play: true })
    same('nor does the closed one in place of one that is refused', hears(3), [0, 0, 0])
    says(plan(5, 0))
    same('but the one after it does', hears(3), [0, 5, 5])
  }

  // File > Import takes its time: another song may be there when the file is chosen, or when the person has answered.
  {
    const { importInto } = await server.ssrLoadModule('/src/recordings/MidiImport.tsx')
    const file = { name: 'Tune.mid', size: 2, read: async () => Uint8Array.of(1, 2) }
    /** What is told and added when the song is replaced by another while `during` is waited for; the first try is refused for its tempos. */
    const brought = async (during) => {
      const [told, added] = [[], []]
      let song = 'A'
      const waits = async (what, answer) => {
        if (what === during) song = 'B'
        return answer
      }
      const editor = {
        open: () => song,
        add: async (params) => {
          added.push(`${song}${params.tempos === false ? ' without tempos' : ''}`)
          if (params.tempos !== false) throw new Error('invalid: import it with `tempos: false`')
          return 'tracks'
        },
        askAlone: () => waits('the question', true),
        tell: (key) => void told.push(key),
      }
      return [await importInto(editor, () => waits('the choice', { ...file, read: () => waits('the reading', Uint8Array.of(1, 2)) })), added, told]
    }
    same('a MIDI file goes into the song that was open', await brought(null), ['tracks', ['A', 'A without tempos'], []])
    for (const during of ['the choice', 'the reading']) same(`and into no other that is there after ${during}`, await brought(during), [null, [], ['recording.replaced']])
    same('nor after the question', await brought('the question'), [null, ['A'], ['recording.replaced']])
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

  // A file an agent gives goes to the host, and its command names it: a draft's own engine is gone when it is merged.
  {
    const { agentSounds } = await server.ssrLoadModule('/src/recordings/agent.ts')
    const refOf = (of) => `kition-asset:${of.repeat(64)}`
    const store = new Map([[refOf('a'), { bytes: Uint8Array.of(1, 2).buffer, mime: 'audio/wav' }]])
    const asked = []
    const host = {
      hasService: () => true,
      service: async (_, { hash }) => {
        asked.push(hash[0])
        return { asset: store.get(`kition-asset:${hash}`) ?? null }
      },
    }
    /**
     * An engine whose song names `named`: it reads a file as the engine does, whose bytes are 7, 8 and its letter, and
     * holds what it is given. A file `x` cannot be read, and `y` cannot be staged.
     */
    const engineOf = (...named) => {
      const held = new Map()
      const reads = []
      const does = {
        missingAssets: () => JSON.stringify(named.filter((ref) => !held.has(ref))),
        giveAsset: (ref, bytes) => void held.set(ref, bytes),
        readRecording: (json, beside) => {
          const { data, path } = JSON.parse(json)
          const letter = data ?? path[0]
          reads.push([letter, beside])
          if (letter === 'x') throw new Error('unsupported-format')
          const told = new TextEncoder().encode(JSON.stringify({ ref: refOf(letter), mime: 'audio/flac', ...(path ? { name: path } : {}) }))
          return Uint8Array.of(7, 8, letter.charCodeAt(0), ...told, told.length, 0, 0, 0)
        },
        stageAsset: (ref, bytes) => {
          held.set(ref, bytes)
          if (ref === refOf('y')) throw new Error('invalid-params')
        },
        releaseAsset: (ref) => void held.delete(ref),
      }
      return { held, reads, invoke: async (method, ...given) => does[method](...given) }
    }
    const [song, draft] = [engineOf(refOf('a')), engineOf(refOf('a'), refOf('f'))]
    const read = agentSounds(host, () => song)
    const add = { name: 'Rain', data: 'b', mimeType: 'audio/flac' }

    const one = await read('recording.add', add, draft)
    same('the bytes an agent gives are kept', one.files.map(({ bytes, mime }) => [[...bytes], mime]), [[[7, 8, 98], 'audio/flac']])
    same('its engine has none of them before the host has', [...draft.held.keys()], [refOf('a')])
    same('and its command names them', await one.params([{ asset: refOf('b') }]), { name: 'Rain', asset: { asset: refOf('b') } })
    same('when the engine has them', [...draft.held.get(refOf('b'))], [7, 8, 98])
    const rename = { command: 'song.set', params: { title: 'Rain' } }
    const addOf = (params) => ({ command: 'recording.add', params: { name: 'Roof', ...params } })
    const named = (asset) => ({ command: 'recording.add', params: { name: 'Roof', asset } })
    const steps = await read('edit.steps', { label: 'Rain', steps: [rename, addOf({ path: 'roof.flac' }), addOf({ data: 'b', mimeType: 'audio/flac' })] }, song)
    same('so are those of several steps', steps.files.map(({ name }) => name ?? null), ['roof.flac', null])
    const [roof, rain] = [{ asset: refOf('r') }, { asset: refOf('b') }]
    same('each in its own', await steps.params([roof, rain]), { label: 'Rain', steps: [rename, named(roof), named(rain)] })

    // A command that names a file a thousand times has it once, and one with more steps than there may be reads none.
    const repeat = engineOf()
    const many = await read('edit.steps', { steps: Array.from({ length: 1_000 }, (_, at) => (at === 1 ? addOf({ path: 'roof again.flac' }) : addOf({ path: 'roof.flac' }))) }, repeat)
    same('a file that is given again and again is read once for each place it is in, and is there once', [repeat.reads, many.files.length], [[['r', 0], ['r', 3]], 1])
    const { steps: all } = await many.params([roof])
    step('and every step names it', all.length === 1_000 && all.every(({ params }) => params.asset === roof && !('path' in params)))
    same('each file is read with what those before it have', [await read('edit.steps', { steps: ['a', 'b', 'c'].map((data) => addOf({ data })) }, repeat).then(({ files }) => files.length), repeat.reads.slice(2)], [3, [['a', 0], ['b', 3], ['c', 6]]])
    const before = repeat.reads.length
    same('no file of too many steps is read', [await read('edit.steps', { steps: Array.from({ length: 1_001 }, () => addOf({ data: 'd' })) }, repeat), repeat.reads.length - before], [null, 0])

    // Whatever fails before the command runs leaves its engine nothing.
    const failed = engineOf()
    const refusal = await read('edit.steps', { steps: [addOf({ data: 'a' }), addOf({ data: 'x' })] }, failed).catch((error) => error.message)
    same('a file that cannot be read', [refusal, failed.held.size], ['unsupported-format', 0])
    const two = await read('edit.steps', { steps: [addOf({ data: 'a' }), addOf({ data: 'y' })] }, failed)
    same('a host that does not keep them', failed.held.size, 0)
    same('an engine that does not take one', [await two.params([{ asset: refOf('a') }, { asset: refOf('y') }]).catch((error) => error.message), failed.held.size], ['invalid-params', 0])
    same('what brings no file is left as it is', [await read('recording.add', { name: 'Rain', asset: refOf('b') }, song), await read('track.add', { name: 'Rain' }, draft)], [null, null])
    same('a draft gets the sounds of its song from the host', [...(draft.held.get(refOf('a')) ?? [])], [1, 2])
    same('and one the host has not is asked for once', asked, ['a', 'f'])
  }

  // A bar number of any size is answered at once, and is a place in the song.
  {
    const bars = new SongTime([[0, 120_000]], [{ start: 0, numerator: 4, denominator: 4 }, { start: 8 * QUARTER, numerator: 3, denominator: 4 }])
    same('where a bar starts', [1, 2, 3, 4, 6].map((bar) => bars.startOf(bar) / QUARTER), [0, 4, 8, 11, 17])
    same('a bar is looked up among those a song can have', [-5, 0, 1e20, Infinity].map((bar) => bars.startOf(bar) / QUARTER), [0, 0, 65_534, 65_534])
    // The keys of an automation, the last of them chosen, on the second quarter note of the third bar.
    const { inBar, placed } = await server.ssrLoadModule('/src/automation/keys.ts')
    const keys = [0, 9 * QUARTER].map((time) => ({ time, value: 1 }))
    const last = (at) => placed(keys, new Set([1]), keys[1].time, at, {})?.[1].time ?? null
    same('a key goes to its place in the bar that is asked for', [2, 4, 21_845].map((bar) => last(inBar(bars, keys[1].time, bar)) / QUARTER), [5, 12, 65_535])
    same('and stays where it is for a bar no song has', [21_846, 1e20, 0].map((bar) => last(inBar(bars, keys[1].time, bar))), [null, null, null])
    same('or a beat after the last', [65_536, 65_537].map((beat) => last(beat * QUARTER)), [65_536 * QUARTER, null])
    const many = Array.from({ length: 1_000 }, (_, at) => [at * QUARTER, 60_000 + at * 100])
    const slow = new SongTime(many, [])
    const seconds = many.slice(0, 500).reduce((all, [, thousandths]) => all + 60_000 / thousandths, 0)
    step('a beat after many tempos is when it sounds, and back', Math.abs(slow.seconds(500 * QUARTER) - seconds) < 1e-9 && Math.abs(slow.beat(seconds) - 500 * QUARTER) < 1e-3)
  }

  // The arrangement draws no more than can be seen, whatever a song repeats.
  {
    const [{ draw }, { roughTime }] = await Promise.all(['/src/arrange/draw.ts', '/src/song/time.ts'].map((path) => server.ssrLoadModule(path)))
    globalThis.window ??= {}
    /** How many boxes are filled for a clip of `duration` that repeats a pattern `round` long with these notes. */
    const boxes = (duration, round, notes, { zoom = 1, from = 0 } = {}) => {
      let count = 0
      const context = new Proxy({}, { get: (_, name) => (name === 'fillRect' ? () => (count += 1) : name === 'measureText' ? () => ({ width: 20 }) : () => undefined), set: () => true })
      const clip = { id: 'c', start: 0, duration, pattern: 'p', recording: null, sourceIn: 0, gain: 0, fadeIn: 0, fadeOut: 0, muted: false }
      const track = { id: 't', name: 'Keys', kind: 'instrument', color: null, clips: [clip] }
      const pattern = { id: 'p', name: 'Rise', duration: round }
      const song = { end: duration, tempos: [{ start: 0, bpm: 120, ramp: false }], meters: [{ start: 0, numerator: 4, denominator: 4 }], sections: [], tracks: [track], patterns: [pattern], recordings: [] }
      const shown = { song, notes: new Map([['p', notes]]), time: roughTime(song), clips: new Set(), section: null, track: null, loop: null, looping: false, preview: {}, peaks: new Map(), hints: {}, missing: () => '' }
      draw({ getContext: () => context, width: 0, height: 0 }, {}, { zoom, from, top: 0, width: 1_000, height: 400 }, shown, () => 'red')
      return count
    }
    const made = (count, start) => Array.from({ length: count }, (_, at) => ({ id: `n${at}`, start: start(at), duration: 100, pitch: 40 + (at % 40), velocity: 1, muted: false }))
    const drawn = (duration, round, notes, view) => boxes(duration, round, notes, view) - boxes(duration, round, [], view)
    const riff = made(16, (at) => (at * QUARTER) / 4)
    same('every note of a riff that is played four times', drawn(16 * QUARTER, 4 * QUARTER, riff), 64)
    for (const [name, count] of [
      ['a pattern shorter than a pixel', drawn(32 * QUARTER, 1, made(1_000, () => 0))],
      ['many notes in a short pattern', drawn(65_536 * QUARTER, QUARTER, made(10_000, (at) => at), { zoom: 0.02 })],
      ['many notes in a long one', drawn(1_000 * QUARTER, 64 * QUARTER, made(10_000, (at) => at * 64), { zoom: 0.1 })],
    ])
      step(`${name} is drawn as it looks`, count > 0 && count <= 40_000, `${count} boxes`)
    const far = { zoom: 12, from: 60_000 * QUARTER }
    step('and a clip as long as the song only where it is in sight', boxes(65_536 * QUARTER, QUARTER, [], far) < 200, `${boxes(65_536 * QUARTER, QUARTER, [], far)} boxes`)
  }
} catch (error) {
  step('ran to its end', false, error.stack)
} finally {
  await server.close()
}
console.log(failures ? `${failures} failed` : 'all passed')
process.exit(failures ? 1 : 0)
