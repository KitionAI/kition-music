/**
 * Plays a song on the sound's own thread: the player of Kition Base (`music-worklet`, WebAssembly)
 * behind messages. The page sends the module's bytes with the node, then:
 *   { plan, id }  a song to play, in place of the one before; { loaded: id } answers, or { refused: id, why },
 *                 and the one before plays on: `why` is what `music_load` says
 *   { sound: key, frames }, then { part, from } for all its samples in order (left, then right), then
 *   { whole, zones }  a sound the plans name, heard once it is whole; `zones` are the eight numbers of each
 *                 recording in the sound of an instrument (`music_sound_zones`); { took: from } answers each
 *                 part, and the page has no more than a few on the way; { forget: key }
 *   { play }, { seek, jump }, { loop: [from, to] }, { click }, { on: [strip, key, pitch, velocity] }, { off: [strip, key] }
 *                 It plays from when the plan sent last is heard.
 *   { gone }  the song it has is closed: nothing plays before another plan is heard
 * { full: key } answers a sound there is no room for, which stays silent.
 * It tells where the song is and how loud the strips are about fifty times a second, with the number
 * (`jump`) of the last seek it knew of.
 */
const EVERY = 1024
/** This long without a sound, nothing is computed until the next message. */
const QUIET_SECONDS = 4

class MusicPlayer extends AudioWorkletProcessor {
  constructor({ processorOptions: { bytes } }) {
    super()
    this.player = new WebAssembly.Instance(new WebAssembly.Module(bytes), {}).exports
    this.playing = false
    this.quiet = 0
    this.since = EVERY
    this.jump = 0
    /** Whether a plan was loaded that is not heard yet, as a long one takes some blocks: until then its strips take no keys. */
    this.fresh = false
    /** Whether the plan it has is of a song that is closed, and no other came since. */
    this.gone = false
    /** Whether it is to play once the plan that was sent last is heard. */
    this.due = false
    /** The keys pressed and let go of that wait for it. */
    this.keys = []
    this.port.onmessage = ({ data }) => this.take(data)
  }

  take(message) {
    const { player } = this
    this.quiet = 0
    if (message.plan) {
      const at = player.music_input(message.plan.byteLength)
      new Uint8Array(player.memory.buffer, at, message.plan.byteLength).set(new Uint8Array(message.plan))
      const why = player.music_load(message.plan.byteLength)
      if (why === 0) {
        this.fresh = true
        this.gone = false
      }
      this.port.postMessage(why < 0 ? { refused: message.id, why } : { loaded: message.id })
    }
    if (message.sound && player.music_sound_begin(message.sound[0], message.sound[1], message.frames) < 0) this.port.postMessage({ full: message.sound })
    if (message.part) {
      const frames = message.part.byteLength / 8
      const at = player.music_sound_input(frames)
      if (at) {
        new Uint8Array(player.memory.buffer, at, message.part.byteLength).set(new Uint8Array(message.part))
        player.music_sound_write(message.from, frames)
      }
      this.port.postMessage({ took: message.from })
    }
    if (message.whole) {
      const { zones } = message
      const at = zones ? player.music_sound_zones(zones.length / 8) : 0
      if (at) new Float64Array(player.memory.buffer, at, zones.length).set(zones)
      player.music_sound_end()
    }
    if (message.forget) player.music_sound_forget(message.forget[0], message.forget[1])
    if (message.loop) player.music_loop(message.loop[0], message.loop[1])
    if (message.gone) this.gone = true
    if (message.play === false) this.play(false)
    if (message.seek !== undefined) {
      player.music_seek(message.seek)
      this.jump = message.jump
    }
    if (message.click !== undefined) player.music_click(message.click)
    if (message.on || message.off) {
      if (this.fresh || this.keys.length) this.keys.push(message)
      else this.key(message)
    }
    if (message.play && (this.fresh || this.gone)) this.due = true
    else if (message.play) this.play(true)
    this.since = EVERY
  }

  key({ on, off }) {
    if (on) this.player.music_note_on(...on)
    if (off) this.player.music_note_off(...off)
  }

  /** Plays the keys that waited: first those pressed, and a block later those let go of, so that each is heard. */
  catchUp() {
    const { keys } = this
    const pressed = keys.filter(({ on }) => on)
    this.keys = pressed.length ? keys.filter(({ off }) => off) : []
    for (const key of pressed.length ? pressed : keys) this.key(key)
  }

  play(on) {
    this.due = false
    this.playing = on
    this.player.music_play(on ? 1 : 0)
  }

  process(_, [[left, right]]) {
    const { player } = this
    const frames = left.length
    if (!this.playing && !this.fresh && this.quiet > QUIET_SECONDS * sampleRate) return true
    const at = player.music_process(frames)
    this.fresh = player.music_is_replacing() === 1
    if (this.keys.length && !this.fresh) this.catchUp()
    if (this.due && !this.fresh && !this.gone) this.play(true)
    const sound = new Float32Array(player.memory.buffer, at, frames * 2)
    left.set(sound.subarray(0, frames))
    right.set(sound.subarray(frames))
    let loud = false
    for (let i = 0; i < sound.length && !loud; i += 1) loud = Math.abs(sound[i]) > 1e-6
    this.quiet = loud ? 0 : this.quiet + frames
    this.since += frames
    if (this.since >= EVERY) {
      this.since = 0
      const strips = player.music_strips()
      const peaks = new Float32Array(player.memory.buffer, player.music_peaks(), strips * 2).slice()
      this.port.postMessage({ position: player.music_position(), at: currentTime + frames / sampleRate, jump: this.jump, peaks }, [peaks.buffer])
    }
    return true
  }
}

registerProcessor('kition-music-player', MusicPlayer)
