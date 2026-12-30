/**
 * Plays the open song in the page. The sound is made on the browser's audio thread
 * (`public/player/worklet.js`); this sends it the song and says where it is.
 */
import type { SongTime } from '../song/time'
import { createStore, type Store } from '../view/store'

export type Loop = { start: number; end: number }
export type PlayerState = {
  playing: boolean
  /** The stretch that repeats, in beats, and whether it does. */
  loop: Loop | null
  looping: boolean
  clicking: boolean
  /** Why nothing can be heard, when it cannot. */
  failure: string | null
  /** How often the sound broke off because the computer was too busy. */
  dropouts: number
}

/**
 * A sound the song plays: what it is called in the plan, whose it is, and how long. That of an instrument
 * is many recordings, and `zones` says of each where it is and what it is for, in eight numbers.
 */
export type PlayedSound = { key: readonly [number, number]; frames: number; recording?: string; instrument?: string; zones?: readonly number[] }
/** Reads samples of a sound: all of the left, then all of the right. */
type ReadSound = (sound: PlayedSound, from: number, frames: number) => Promise<Uint8Array>

/**
 * What may still come when the song is over and nothing is heard, in samples: `rings`, up to where a
 * sampler is at a recording it plays to its end, and `echo`, the longest silence between the echoes of a delay.
 */
export type Tail = { rings: number; echo: number }

type Heard = { position?: number; at?: number; /** The last seek it knew of. */ jump?: number; peaks?: Float32Array; refused?: number; /** What the player says to a plan it refuses. */ why?: number; loaded?: number; full?: readonly [number, number]; /** The start of a part of a sound it has taken. */ took?: number }
type Stats = { underrunEvents?: number }

/**
 * How long the sound is computed ahead, in seconds. With the least there is, one block, the sound broke off
 * several times a minute on a computer that does other things too; with this a key is heard 7 ms later.
 */
const AHEAD = 0.005
const KEY = 1
/** Said to a plan that cannot be played. The engine refuses all others, so its effects take more memory than there is. */
const UNPLAYABLE = -2
/** How many samples of a sound are sent at once: the audio thread copies them between two blocks. */
const PART = 65_536
/** How many of them are on the way at most: more at once, and a block of the song comes too late. */
const PARTS = 2
/** By then a sound that was forgotten has faded out (milliseconds). */
const FADED = 500
/** How loud the metronome is. */
const CLICK = 0.35
/** Less loud than this is silence. */
const QUIET = 0.001
/** Once the song is over, playing stops after this long a silence, or this long after its end whatever sounds (seconds), as an export does. */
const SILENCE = 0.5
const LONGEST = 30

export class Player {
  readonly state: Store<PlayerState> = createStore<PlayerState>({ playing: false, loop: null, looping: false, clicking: false, failure: null, dropouts: 0 })
  private context: AudioContext | null = null
  private node: AudioWorkletNode | null = null
  private starting: Promise<void> | null = null
  /** Why there is no audio thread, or none that plays: the next press starts another. */
  private fault: string | null = null
  /** Why the engine makes no plan of the song. */
  private refusal: string | null = null
  private rate = 48_000
  private time: SongTime | null = null
  /** What is played, kept for an audio thread that starts later. */
  private plan: Uint8Array | null = null
  private strips: readonly string[] = []
  /** The end of the song in beats. */
  private end = 0
  /** What comes after it, asked for once the song is over. */
  private tail: { ask: (() => Promise<Tail>) | null; known: Tail | null } = { ask: null, known: null }
  /** Where in the song something was heard last, in samples. */
  private loud = 0
  private plans = 0
  /** The sounds the song plays, and those this audio thread has or is being sent. */
  private sounds: readonly PlayedSound[] = []
  private read: ReadSound | null = null
  private readonly sent = new Set<string>()
  /** Those of them it has no room for. */
  private readonly noRoom = new Set<string>()
  /** Those of them that could not be read. */
  private readonly unread = new Set<string>()
  /** When it was last told to forget one: its room is free once it has faded out. */
  private forgot = -Infinity
  /** The parts of a sound that the audio thread has not taken yet, and what sends the next one. */
  private underWay = 0
  private goOn: (() => void) | null = null
  private sending: Promise<void> | null = null
  /** What is on its way (`expect`); another set for another song. */
  private coming = new Set<Promise<unknown>>()
  /** How often sounds came (`came`), and up to which time `setSounds` was told of them. */
  arrivals = 0
  private known = 0
  /** Whether playing begins once the audio thread has the sounds of the song: without them their first notes would be silent. */
  private waits = false
  /** Where the song is, in samples, at `at` on the audio clock (seconds). */
  private heard = { position: 0, at: 0 }
  /** How often it was sent elsewhere: what was heard before the last time is not where the song is. */
  private jumps = 0
  private peaks: Float32Array = new Float32Array()
  /** Whether no picture has shown them yet. */
  private unseen = false
  private keys = 0
  private readonly held = new Map<number, { track: string; pitch: number; velocity: number }>()
  private readonly frames = new Set<() => void>()
  private drawing = 0
  private closed = false

  constructor(private readonly base: string) {}

  /** Makes everything ready, without a sound: a browser lets a page be heard only after a press. */
  prepare(rate: number): void {
    if (this.fault || rate !== this.rate) {
      const beat = this.beat()
      this.close(false)
      if (rate !== this.rate) this.plan = null
      this.rate = rate
      this.heard = { position: this.sample(beat), at: 0 }
    }
    this.closed = false
    this.starting ??= this.start()
  }

  private async start(): Promise<void> {
    let context: AudioContext | null = null
    try {
      context = new AudioContext({ latencyHint: AHEAD, sampleRate: this.rate })
      this.context = context
      if (!context.audioWorklet) throw new Error('this browser has no AudioWorklet')
      const [bytes] = await Promise.all([
        fetch(new URL('./engine/kition_music_player.wasm', this.base)).then(async (answer) => {
          if (!answer.ok) throw new Error(`the player was not found (${answer.status})`)
          return answer.arrayBuffer()
        }),
        context.audioWorklet.addModule(new URL('./player/worklet.js', this.base).href),
      ])
      if (this.context !== context) return
      const node = new AudioWorkletNode(context, 'kition-music-player', { numberOfInputs: 0, outputChannelCount: [2], processorOptions: { bytes } })
      node.port.onmessage = ({ data }: MessageEvent<Heard>) => this.node === node && this.listen(data)
      node.onprocessorerror = () => this.node === node && this.fail('the player stopped')
      node.connect(context.destination)
      this.node = node
      this.tell()
    } catch (error) {
      if (this.context === context) this.fail(error instanceof Error ? error.message : String(error))
    }
  }

  private fail(why: string): void {
    this.fault = why
    this.waits = false
    this.state.set({ failure: why, playing: false })
  }

  /** Tells a new audio thread all it is to know. */
  private tell(): void {
    for (const keys of [this.sent, this.noRoom, this.unread]) keys.clear()
    this.sendPlan()
    this.sendSounds()
    this.sendLoop()
    this.send({ ...this.jump(), click: this.state.get().clicking ? CLICK : 0, play: false })
    this.begin()
    // Keys that were pressed before it was there, and are still held.
    for (const [key, { track, pitch, velocity }] of this.held) {
      const strip = this.strips.indexOf(track)
      if (strip >= 0) this.send({ on: [strip, key, pitch, velocity] })
    }
  }

  /** What is sent before the audio thread is there, `tell` tells it. */
  private send(message: object, transfer: Transferable[] = []): void {
    this.node?.port.postMessage(message, transfer)
  }

  /** What sends the audio thread to where the song is now. */
  private jump(): { seek: number; jump: number } {
    this.jumps += 1
    this.loud = 0
    return { seek: this.heard.position, jump: this.jumps }
  }

  private sendPlan(): void {
    if (!this.plan) return
    this.plans += 1
    const bytes = this.plan.slice().buffer
    this.send({ plan: bytes, id: this.plans }, [bytes])
  }

  /**
   * The sounds of the song as they were at the time `asOf` of `arrivals`; each is sent to the audio thread once, and is
   * heard when all of it is there.
   */
  setSounds(sounds: readonly PlayedSound[], read: ReadSound | null, asOf = this.arrivals): void {
    this.sounds = sounds
    this.read = read
    this.known = asOf
    this.again(this.unread)
    this.sendSounds()
    this.begin()
  }

  /**
   * Something of the song is on its way, as the recordings of a piano are: what is played before it is
   * there waits for it, also when it cannot be had, until that is known. The answer lets go of the wait, when
   * the song needs it no more; what takes its place is expected in the same turn.
   */
  expect(sounds: Promise<unknown>): () => void {
    const { coming } = this
    coming.add(sounds)
    const over = () => {
      // Those of another song are nothing to this one.
      if (coming.delete(sounds) && coming === this.coming) this.begin()
    }
    void sounds.then(over, over)
    return () => void Promise.resolve().then(over)
  }

  /** Sounds came that `setSounds` is to be told of: what is not played yet waits for that too. */
  came(): void {
    this.arrivals += 1
  }

  /** Whether the audio thread has every sound of the song that there is and that it has room for. */
  private get whole(): boolean {
    return !this.coming.size && this.known === this.arrivals && !this.sending && this.sounds.every(({ key }) => this.sent.has(key.join()))
  }

  /** Plays, when that was asked for and nothing is waited for. */
  private begin(): void {
    if (!this.waits || !this.node || !this.plan || !this.whole) return
    this.waits = false
    this.heard = { ...this.heard, at: this.context?.currentTime ?? 0 }
    this.send({ play: true })
    this.draw()
  }

  private sendSounds(): void {
    const { node, sending } = this
    if (!node || sending) return
    const all = new Map(this.sounds.map((sound) => [sound.key.join(), sound]))
    for (const key of this.sent) {
      if (all.has(key)) continue
      this.sent.delete(key)
      this.send({ forget: key.split(',').map(Number) })
      this.forgot = performance.now()
      this.again(this.noRoom)
    }
    const next = [...all].find(([key]) => !this.sent.has(key))
    if (!next || !this.read) return
    this.sent.add(next[0])
    const { read } = this
    this.sending = this.sendSound(node, next[1], read)
      // Not again until the song changes: what cannot be read now cannot be read at once after.
      .catch(() => {
        if (this.read === read) this.unread.add(next[0])
        else this.sent.delete(next[0])
      })
      .finally(() => {
        this.sending = null
        this.sendSounds()
        this.begin()
      })
  }

  /** Has these sounds sent again. */
  private again(keys: Set<string>): void {
    for (const key of keys) this.sent.delete(key)
    keys.clear()
  }

  /** Part by part, as the audio thread takes them: it has no time for a long sound at once. */
  private async sendSound(node: AudioWorkletNode, sound: PlayedSound, read: ReadSound): Promise<void> {
    node.port.postMessage({ sound: sound.key, frames: sound.frames })
    for (let from = 0; from < sound.frames; from += PART) {
      const part = (await read(sound, from, Math.min(PART, sound.frames - from))).slice().buffer
      // Another audio thread is told anew; and no song plays it any more once it is closed.
      if (this.node !== node || this.noRoom.has(sound.key.join()) || !this.read) return
      node.port.postMessage({ part, from }, [part])
      this.underWay += 1
      if (this.underWay >= PARTS) await new Promise<void>((resolve) => (this.goOn = resolve))
    }
    node.port.postMessage({ whole: true, zones: sound.zones })
  }

  private sendLoop(): void {
    const { loop, looping } = this.state.get()
    this.send({ loop: loop && looping ? [this.sample(loop.start), this.sample(loop.end)] : [0, 0] })
  }

  /** So many parts of a sound are still on the way: the next one may go. */
  private taken(left: number): void {
    this.underWay = left
    this.goOn?.()
    this.goOn = null
  }

  /** Why the song is not heard, or not all of it. */
  private why(): string | null {
    return this.refusal ?? (this.noRoom.size ? 'the audio files are too long together to all be played here' : null)
  }

  /** The song as it is now is not played; what was played before is another. */
  private refuse(why: string | null): void {
    this.refusal = why
    if (this.state.get().playing) this.pause()
    this.state.set({ failure: why })
  }

  private listen({ position, at, jump, peaks, refused, why, loaded, full, took }: Heard): void {
    if (took !== undefined) this.taken(this.underWay - 1)
    if (full) {
      this.noRoom.add(full.join())
      if (performance.now() - this.forgot < FADED * 2) {
        setTimeout(() => {
          this.again(this.noRoom)
          this.state.set({ failure: this.why() })
          this.sendSounds()
        }, FADED)
      }
    }
    if (refused !== undefined) {
      // One that was sent since is answered on its own.
      if (refused === this.plans) this.refuse(why === UNPLAYABLE ? 'the song needs more memory for its effects than the player has. Remove or shorten a delay or a reverb.' : 'the song was refused')
    } else if (loaded !== undefined || full) this.state.set({ failure: this.why() })
    if (position === undefined || at === undefined || jump !== this.jumps) return
    this.heard = { position, at }
    if (peaks) {
      // Pictures come slower than these at times: the loudest since the last one is shown.
      const { peaks: before, unseen } = this
      this.peaks = unseen && before.length === peaks.length ? peaks.map((peak, at) => Math.max(peak, before[at]!)) : peaks
      this.unseen = true
      this.draw()
    }
    const { playing, loop, looping } = this.state.get()
    if (!playing || this.waits) return
    const stats = (this.context as (AudioContext & { playbackStats?: Stats }) | null)?.playbackStats
    if (stats?.underrunEvents) this.state.set({ dropouts: stats.underrunEvents })
    const end = this.sample(this.end)
    // A loop goes on; from behind it, the song plays to its end.
    const round = looping && loop !== null && position <= this.sample(loop.end)
    // As it is now, not at its loudest since the last picture: a page nobody sees draws none.
    if (!peaks?.every((peak) => peak < QUIET)) this.loud = position
    if (end > 0 && position > end && !round && this.isOver(position, end)) this.halt(end)
  }

  /** Whether nothing more is to come at `position`, after the song's `end`. */
  private isOver(position: number, end: number): boolean {
    if (position >= end + LONGEST * this.rate) return true
    const { tail } = this
    if (tail.ask) {
      // The engine of a song that was replaced answers no more.
      void tail.ask().catch(() => ({ rings: 0, echo: 0 })).then((known) => (tail.known = known))
      tail.ask = null
    }
    const { known } = tail
    return known !== null && position - Math.max(end, this.loud, known.rings) >= SILENCE * this.rate + known.echo
  }

  /**
   * The song as it is now: what is played (`playPlan`; `null` when the engine makes none, and `refusal`
   * why), its time, its strips by track id, its end in beats and what tells what comes after it.
   */
  load(plan: Uint8Array | null, time: SongTime, strips: readonly string[], end: number, tail: () => Promise<Tail>, refusal: string | null = null): void {
    const before = this.time
    const beat = this.beat()
    this.time = time
    this.end = end
    this.tail = { ask: tail, known: null }
    this.refusal = refusal
    if (plan) {
      this.plan = plan
      this.strips = strips
      this.sendPlan()
    } else this.refuse(refusal)
    if (this.state.get().looping) this.sendLoop()
    // Another tempo: the same beat is at another time.
    if (before && Math.abs(before.seconds(beat) - time.seconds(beat)) > 1e-6) this.seek(beat)
  }

  /** Forgets the song: it is closed, and another may take its place. What is heard of it stops, and its loop is let go of. */
  reset(): void {
    for (const [key, { track }] of this.held) {
      const strip = this.strips.indexOf(track)
      if (strip >= 0) this.send({ off: [strip, key] })
    }
    this.held.clear()
    // First, so that nothing that is let go of here starts what was to be played.
    this.halt(0)
    this.coming = new Set()
    this.setSounds([], null)
    this.setLoop(null)
    // What the audio thread has of it is not heard any more, however long the next song takes to be ready there.
    this.send({ gone: true })
    this.time = null
    this.plan = null
    this.refusal = null
    this.strips = []
    this.end = 0
    this.tail = { ask: null, known: null }
    this.peaks = new Float32Array()
    this.state.set({ failure: this.fault })
  }

  private sample = (beat: number) => Math.round((this.time?.seconds(beat) ?? 0) * this.rate)

  /** The beat that is heard now. */
  beat(): number {
    if (!this.time) return 0
    const { playing, loop, looping } = this.state.get()
    let { position } = this.heard
    if (playing && !this.waits && this.context) {
      const late = this.context.outputLatency || this.context.baseLatency || 0
      position += (this.context.currentTime - late - this.heard.at) * this.rate
      const [from, to] = loop && looping ? [this.sample(loop.start), this.sample(loop.end)] : [0, 0]
      if (to > from && position >= to && this.heard.position <= to) position = from + ((position - from) % (to - from))
    }
    // Whole units: a place is kept as a sample, which is a hair off the beat it is for.
    return Math.max(0, Math.round(this.time.beat(Math.max(0, position) / this.rate)))
  }

  play(): void {
    if (this.refusal) return
    this.prepare(this.rate)
    void this.context?.resume()
    const { loop, looping } = this.state.get()
    // Past the end there is nothing to hear.
    if (this.end > 0 && this.heard.position >= this.sample(this.end)) this.seek(looping && loop ? loop.start : 0)
    this.waits = true
    this.state.set({ playing: true })
    this.begin()
  }

  pause(): void {
    this.halt(this.sample(this.beat()))
  }

  private halt(position: number): void {
    this.waits = false
    this.state.set({ playing: false })
    this.heard = { position, at: this.context?.currentTime ?? 0 }
    this.send({ play: false, ...this.jump() })
    this.draw()
  }

  toggle = () => (this.state.get().playing ? this.pause() : this.play())

  seek(beat: number): void {
    const position = this.sample(Math.max(0, beat))
    this.heard = { position, at: this.context?.currentTime ?? 0 }
    this.send(this.jump())
    this.draw()
  }

  /** The stretch that repeats; `null` lets go of it. */
  setLoop(loop: Loop | null, looping = loop !== null): void {
    this.state.set({ loop, looping: looping && loop !== null })
    this.sendLoop()
  }

  setClicking(clicking: boolean): void {
    this.state.set({ clicking })
    this.send({ click: clicking ? CLICK : 0 })
  }

  /** Plays a key on a track's instrument until the answer is called. */
  press(track: string | null, pitch: number, velocity = 0.8): () => void {
    const strip = this.strips.indexOf(track ?? '')
    if (strip < 0 || this.refusal) return () => undefined
    this.prepare(this.rate)
    void this.context?.resume()
    this.keys += KEY
    const key = this.keys
    this.held.set(key, { track: track ?? '', pitch, velocity })
    this.send({ on: [strip, key, pitch, velocity] })
    return () => {
      if (!this.held.delete(key)) return
      const now = this.strips.indexOf(track ?? '')
      if (now >= 0) this.send({ off: [now, key] })
    }
  }

  /** Plays a key for a moment: a note that was just drawn or moved. */
  touch(track: string | null, pitch: number, velocity = 0.8): void {
    const release = this.press(track, pitch, velocity)
    window.setTimeout(release, 180)
  }

  /** The highest level of a track since the last look, left and right. */
  levels(track: string): readonly [number, number] {
    const strip = this.strips.indexOf(track)
    return [this.peaks[strip * 2] ?? 0, this.peaks[strip * 2 + 1] ?? 0]
  }

  /** Calls `frame` before each picture while something is heard, and once after every change. */
  onFrame(frame: () => void): () => void {
    this.frames.add(frame)
    frame()
    return () => this.frames.delete(frame)
  }

  private draw(): void {
    if (this.drawing || this.closed) return
    this.drawing = requestAnimationFrame(() => {
      this.drawing = 0
      for (const frame of [...this.frames]) frame()
      this.unseen = false
      if (this.state.get().playing) this.draw()
    })
  }

  close(forGood = true): void {
    this.closed = forGood
    cancelAnimationFrame(this.drawing)
    this.drawing = 0
    this.node?.disconnect()
    void this.context?.close()
    this.context = null
    this.node = null
    this.taken(0)
    this.starting = null
    this.fault = null
    this.waits = false
    this.state.set({ playing: false })
  }
}
