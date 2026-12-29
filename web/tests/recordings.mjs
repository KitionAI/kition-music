// Sounds from files, on the sample song: node tests/recordings.mjs [chromium|webkit].
// A WAV file is let go of over the arrangement: it gets a track, its clip shows its shape and is heard;
// the host keeps its bytes, and has them again when the song is opened. A copy of a part of it plays the
// same part at another tempo. A sampler plays it. What is no sound, or cannot be read, and a host that keeps
// nothing, are told, and the other files come in. One let go of on a track's name comes in as well. Files that
// are read while the song is opened anew are not put into the new one. A sound the engine let go of is given to it again when an undo brings it back, also
// when it was refused in between, while the song did not name it. One it refuses while the song does is not
// given again after every change, and its clip says so, as does one whose file is not as long as the song says.
// A long one goes to the audio thread as that takes it, a few parts at a time.
import { readFileSync } from 'node:fs'
import { QUARTER, withEditor } from './editor.mjs'

/** What the engine says, in its own words: from its source, so that no other are played here in its place. */
function said(file, sentence) {
  const found = sentence.exec(readFileSync(new URL(`../../${file}`, import.meta.url), 'utf8'))
  if (!found) throw new Error(`the engine does not say ${sentence} in ${file}`)
  return found[1]
}
const RULES = 'crates/engine/model/src/recordings.rs'
const FULL = `invalid-params: ${said(RULES, /"(the song's audio files would be larger[^"]*)"/)}${said(RULES, /"\{most\}(: [^"{]*)"/)}`
const FOREIGN = `invalid-params: ${said('bindings/wasm/src/recordings.rs', /"(the bytes are not those of \{reference\}[^"]*)"/)}`
const LOST = `unavailable: ${said('bindings/wasm/src/recordings.rs', /missing = \|\| unavailable\(format!\("([^"]*)"/)}`
const OTHER = `invalid-params: ${said('bindings/wasm/src/recordings.rs', /"(the recording \{:\?\} \(\{\}\) says that its audio file [^"]*)"/)}`

/** A tone as a WAV file, its second half silent: two seconds of it at 44.1 kHz, or as long and as fine as asked. */
function tone(frequency = 440, rate = 44_100, seconds = 2) {
  const frames = rate * seconds
  const wav = Buffer.alloc(44 + frames * 2)
  wav.write('RIFF', 0)
  wav.writeUInt32LE(36 + frames * 2, 4)
  wav.write('WAVEfmt ', 8)
  wav.writeUInt32LE(16, 16)
  wav.writeUInt16LE(1, 20)
  wav.writeUInt16LE(1, 22)
  wav.writeUInt32LE(rate, 24)
  wav.writeUInt32LE(rate * 2, 28)
  wav.writeUInt16LE(2, 32)
  wav.writeUInt16LE(16, 34)
  wav.write('data', 36)
  wav.writeUInt32LE(frames * 2, 40)
  for (let at = 0; at < frames / 2; at += 1) wav.writeInt16LE(Math.round(26_000 * Math.sin((2 * Math.PI * frequency * at) / rate)), 44 + at * 2)
  return [...wav]
}

await withEditor(async ({ page, kit, open, at, drag, chooseTrack, clips, says, step, until, agent, inspect, meter, shot }) => {
  const undo = () => page.keyboard.press(process.platform === 'darwin' ? 'Meta+z' : 'Control+z')
  const heads = (frame = kit) => frame.locator('.music-head-name').allInnerTexts()
  const said = (frame = kit) => frame.locator('.kui-toast').allInnerTexts()
  /** Lets go of files over a part of the page, `x` and `y` from its corner, as a person who drags them in. */
  const letGo = (part, files, x = 5, y = 5) =>
    part.evaluate(
      (element, { x, y, files: all }) => {
        const data = new DataTransfer()
        for (const { name, bytes } of all) data.items.add(new File([new Uint8Array(bytes)], name))
        const { left, top } = element.getBoundingClientRect()
        const about = { bubbles: true, cancelable: true, dataTransfer: data, clientX: left + x, clientY: top + y }
        for (const kind of ['dragover', 'drop']) element.dispatchEvent(new DragEvent(kind, about))
      },
      { x, y, files },
    )
  /** Lets go of files at a point of the page, over the arrangement. */
  const drop = async (frame, point, files) => {
    const surface = frame.getByTestId('music-canvas')
    const box = await surface.boundingBox()
    await letGo(surface, files, point.x - box.x, point.y - box.y)
  }
  /** The colour of the arrangement at a point of the page. */
  const colour = async (point, frame = kit) => {
    const canvas = frame.locator('[data-testid="music-canvas"] canvas')
    const box = await canvas.boundingBox()
    return canvas.evaluate((element, { x, y }) => {
      const ratio = element.width / element.getBoundingClientRect().width
      return [...element.getContext('2d').getImageData(Math.round(x * ratio), Math.round(y * ratio), 1, 1).data].join()
    }, { x: point.x - box.x, y: point.y - box.y })
  }
  const loudest = (name, during = 1500) =>
    kit
      .getByTestId('music-head')
      .filter({ hasText: name })
      .first()
      .locator('.music-head-edge > span')
      .evaluate(
        (bar, wait) =>
          new Promise((done) => {
            const [last, most] = [performance.now() + wait, { of: 0 }]
            const look = () => {
              most.of = Math.max(most.of, Number(/scaleY\(([\d.]+)/.exec(bar.style.transform)?.[1] ?? 0))
              if (performance.now() < last) requestAnimationFrame(look)
              else done(most.of)
            }
            look()
          }),
        during,
      )

  const before = await heads()
  await chooseTrack('Lead')
  await drop(kit, await at(16, 3), [{ name: 'Tone.wav', bytes: tone() }])
  await says('a file gets a track', heads, [...before.slice(0, 4), 'Tone', ...before.slice(4)])
  await says('its clip starts where it was let go of', async () => (await clips()).map((clip) => clip.replace(/ to .*/, '')), ['Tone, from 5.1'])
  step('the host keeps its bytes', (await page.evaluate(() => window.devHost.assets().length)) === 1)

  // The tone fills the first half of its clip, the second is silent.
  const [row, beats] = [4, Number((await kit.locator('[data-testid="music-canvas"] canvas').getAttribute('data-quarter')) ?? 16)]
  const inside = async (pixels) => {
    const point = await at(16, row)
    return { x: point.x + pixels, y: point.y + 10 }
  }
  const wave = await until(async () => (await colour(await inside(2))) !== (await colour(await inside(beats * 3))), true)
  step('its shape is drawn', wave)
  await shot('recording')

  await undo()
  await says('one step to undo', heads, before)
  await page.keyboard.press(process.platform === 'darwin' ? 'Meta+Shift+z' : 'Control+Shift+z')
  await says('and to redo', heads, [...before.slice(0, 4), 'Tone', ...before.slice(4)])

  const ruler = await at(16, -2)
  await page.mouse.click(ruler.x, ruler.y)
  await page.keyboard.press('Space')
  const heard = await loudest('Tone')
  step('it is heard', heard > 0.3, String(heard))
  await page.keyboard.press('Space')

  // A second file on the same track, after the first.
  await drop(kit, await at(32, row), [{ name: 'Higher.wav', bytes: tone(660) }])
  await says('another on the same track', async () => (await clips()).map((clip) => clip.replace(/ to .*/, '')), ['Tone, from 5.1', 'Higher, from 9.1'])
  await drag(await at(17, row), await at(41, row))
  await says('it is moved', async () => (await clips()).map((clip) => clip.replace(/ to .*/, '')), ['Higher, from 9.1', 'Tone, from 11.1'])
  await undo()

  // From bar 13 on the song is half as fast. A clip that begins 1 beat into the sound, 0.652 s, is half a
  // beat into it there.
  const track = async () => (await inspect()).tracks.find((one) => one.name === 'Tone')
  const [cut] = (await track()).clips
  await agent([
    { command: 'song.setTempo', params: { tempos: [{ start: 0, bpm: 92 }, { start: 48 * QUARTER, bpm: 46 }] } },
    { command: 'clip.set', params: { id: cut.id, start: 17 * QUARTER, duration: QUARTER, sourceIn: QUARTER } },
  ])
  await says('a clip that begins inside its sound', async () => (await clips())[0], 'Tone, from 5.2 to 5.3')
  const parts = async () => (await track()).clips.map((clip) => [clip.start / QUARTER, (clip.sourceIn ?? 0) / QUARTER])
  const known = await parts()
  await drag(await at(17.5, row), await at(56.5, row), { key: 'Alt' })
  await says('a copy at half the tempo begins at the same moment of it', parts, [...known, [56, 0.5]])
  await undo()
  await says('undo the copy', parts, known)
  const [middle, paste] = [await at(17.5, row), await at(60, -2)]
  await page.mouse.click(middle.x, middle.y)
  await page.keyboard.press('ControlOrMeta+c')
  await page.mouse.click(paste.x, paste.y)
  await page.keyboard.press('ControlOrMeta+v')
  await says('and so does one that is pasted', parts, [...known, [60, 0.5]])
  await undo()
  // Where the tempo moves, a copy begins where the engine has a clip begin that is moved there.
  await agent([{ command: 'song.setTempo', params: { tempos: [{ start: 0, bpm: 92 }, { start: 48 * QUARTER, bpm: 46, ramp: true }, { start: 64 * QUARTER, bpm: 138 }] } }])
  await page.waitForTimeout(300)
  await drag(await at(17.5, row), await at(56.5, row), { key: 'Alt' })
  await says('a copy where the tempo moves', async () => (await parts()).length, 3)
  const byHand = (await track()).clips.at(-1).sourceIn
  await undo()
  await says('undo that one', parts, known)
  await agent([{ command: 'clip.move', params: { ids: [cut.id], startBy: 39 * QUARTER } }])
  const byEngine = (await track()).clips.at(-1).sourceIn
  step('is as far into its sound as one the engine moves there', byHand > 0 && byHand < QUARTER && byHand === byEngine, `${byHand}, ${byEngine}`)
  await agent([
    { command: 'song.setTempo', params: { tempos: [{ start: 0, bpm: 92 }] } },
    { command: 'clip.set', params: { id: cut.id, start: cut.start, duration: cut.duration, sourceIn: 0 } },
  ])
  await says('as it was', parts, [[16, 0], [32, 0]])

  // A sampler takes the first sound of the song.
  await chooseTrack('Bass')
  await kit.getByTestId('music-panel-sound').click()
  await kit.getByTestId('music-sound-kind').selectOption('sampler')
  await says('a sampler plays a sound of the song', () => kit.getByTestId('music-sampler-sound').evaluate((select) => select.selectedOptions[0]?.textContent), 'Tone')
  await says('its own key is called by its name', () => kit.getByTestId('music-param-root').locator('input[type=range]').getAttribute('aria-valuetext'), '60 C4')
  step('playing it to its end is on or off', (await kit.getByTestId('music-param-oneShot').getByRole('switch').count()) === 1)
  await shot('sampler')
  const key = await kit.locator('[data-testid="music-sound-keys"] [data-pitch="60"]').boundingBox()
  const bass = await meter('Bass')
  step('its track is silent', bass.quiet < 0.01, String(bass.quiet))
  await page.mouse.move(key.x + 6, key.y + key.height - 6)
  await page.mouse.down()
  await page.waitForTimeout(400)
  const sampled = await bass.most()
  step('until a key plays the sound', sampled > 0.3, String(sampled))
  await page.mouse.up()
  await until(async () => (await bass.now()) < 0.01, true)
  step('and again when it is let go of', (await bass.now()) < 0.01, String(await bass.now()))

  await drop(kit, await at(16, 3), [{ name: 'Notes.txt', bytes: [104, 105] }])
  await until(async () => (await said()).length > 0, true)
  step('what is no sound is told', (await said()).some((text) => text.includes('Notes.txt')), (await said()).join(' | '))
  await drop(kit, await at(16, 3), [{ name: 'Broken.wav', bytes: [1, 2, 3, 4] }])
  await until(async () => (await said()).some((text) => text.includes('Broken.wav')), true)
  step('and a file that cannot be read', (await said()).some((text) => text.includes('Broken.wav')), (await said()).join(' | '))

  // Of several files those that can be read come in; the others are told, and what is too large is not read.
  await kit.evaluate(() => {
    const [read, size] = [File.prototype.arrayBuffer, Object.getOwnPropertyDescriptor(Blob.prototype, 'size').get]
    window.asked = []
    /** How many files are open at once, and the most there were. */
    window.reads = { open: 0, most: 0 }
    File.prototype.arrayBuffer = function () {
      const { reads } = window
      window.asked.push(this.name)
      reads.open += 1
      reads.most = Math.max(reads.most, reads.open)
      const bytes = this.name === 'Gone.wav' ? Promise.reject(new DOMException('The file is gone.', 'NotFoundError')) : read.call(this)
      return bytes.finally(() => void (reads.open -= 1))
    }
    Object.defineProperty(File.prototype, 'size', { get() { return this.name === 'Huge.wav' ? 600 * 2 ** 20 : size.call(this) } })
  })
  const now = await heads()
  const tells = (name) => async () => (await said()).some((text) => text.includes(name))
  await drop(kit, await at(64, 5), ['Gone.wav', 'Huge.wav', 'Song.txt', 'Third.wav'].map((name) => ({ name, bytes: tone(880) })))
  await says('the file that can be read comes in', async () => (await heads()).filter((name) => !now.includes(name)), ['Third'])
  await says('one that is gone is told', tells('Gone.wav'), true)
  await says('and one that is too large', tells('Huge.wav'), true)
  await says('which nobody read', () => kit.evaluate(() => window.asked), ['Gone.wav', 'Third.wav'])
  await says('one file is read at a time', () => kit.evaluate(() => window.reads), { open: 0, most: 1 })
  await undo()
  await says('one step to undo them', heads, now)

  // What goes wrong while a file is chosen is told too.
  const choose = async (answer) => {
    await page.evaluate((how) => window.devHost.scriptHostPick(how ?? (() => { throw new Error('the chooser is broken') })), answer)
    const empty = await at(64, 5)
    await page.mouse.click(empty.x, empty.y, { button: 'right' })
    await kit.getByTestId('music-import-here').click()
  }
  await choose('Nowhere.wav')
  await says('a chosen file that is not there is told', tells('Nowhere.wav'), true)
  await choose(null)
  await says('and that none can be chosen', tells('the chooser is broken'), true)

  // The song is opened anew while the second of two files is still taken in.
  const saved = () => until(() => page.evaluate(() => window.devHost.changes.at(-1)?.dirty === false), true)
  await saved()
  await page.evaluate(() => {
    const kept = window.devHost.files.get('Sample.kmusic')
    window.kept = { bytes: kept.bytes.slice(0), version: kept.version }
  })
  const [first] = (await inspect()).tracks
  await agent([{ command: 'track.rename', params: { id: first.id, name: 'Beat' } }])
  await says('the song is changed', async () => (await heads())[0], 'Beat')
  await saved()
  await kit.evaluate(() => {
    const { postMessage } = MessagePort.prototype
    window.holds = []
    MessagePort.prototype.postMessage = function (...message) {
      if (JSON.stringify(message[0], (_, value) => (ArrayBuffer.isView(value) || value instanceof ArrayBuffer ? null : value))?.includes('Slow.wav')) window.holds.push(() => postMessage.apply(this, message))
      else postMessage.apply(this, message)
    }
  })
  await drop(kit, await at(64, 5), [{ name: 'Tone.wav', bytes: tone() }, { name: 'Slow.wav', bytes: tone(550) }])
  await says('the second file is on its way', () => kit.evaluate(() => window.holds.length), 1)
  await page.evaluate(() => {
    const { bytes } = window.kept
    window.devHost.files.set('Sample.kmusic', { bytes, version: window.devHost.files.get('Sample.kmusic').version + 1 })
  })
  await until(async () => (await heads())[0], 'Drums')
  await page.waitForTimeout(2500)
  await says('the song is opened anew', heads, now)
  await kit.evaluate(() => window.holds.splice(0).forEach((send) => send()))
  await page.waitForTimeout(600)
  await says('and gets none of them', heads, now)
  step('which is told', (await said()).some((text) => text.includes('opened anew')), (await said()).join(' | '))

  // Opened again as it was saved: the sound comes from the host.
  await until(() => page.evaluate(() => window.devHost.changes.at(-1)?.dirty === false), true)
  await page.evaluate(() => window.devHost.reload())
  const again = await (await page.waitForSelector('#kit')).contentFrame()
  await again.locator('.kui-app[data-ready]').first().waitFor({ state: 'attached', timeout: 60000 })
  await says('it is there when the song is opened again', () => heads(again), [...before.slice(0, 4), 'Tone', ...before.slice(4)])
  await until(async () => (await colour(await inside(2))) !== (await colour(await inside(beats * 3))), true)
  step('with its shape', (await colour(await inside(2))) !== (await colour(await inside(beats * 3))))

  // The engine as it is when it is out of room or gets a wrong file, played at its messages: it would take a gigabyte of files.
  const [spot, second, sound, silence, begin] = [await at(16, 3), await at(40, 3), await inside(2), await inside(beats * 3), await at(16, -2)]
  await page.addInitScript(() => {
    // `takes`: a file that is refused is kept all the same, so that nobody gives it again. `named`: the song names
    // the one that is gone. `holds`: the next answer to what is missing waits for `window.release`. `asked`: how
    // often the page asked what is missing.
    window.shelf = { gone: null, lost: '', refuses: null, takes: false, named: true, holds: false, asked: 0, given: 0 }
    const { postMessage } = Worker.prototype
    Worker.prototype.postMessage = function (message, ...rest) {
      const { shelf } = window
      const { method, name, args } = message?.request ?? {}
      const answer = (more) => queueMicrotask(() => this.dispatchEvent(new MessageEvent('message', { data: { id: message.id, ...more } })))
      if (method === 'invoke' && shelf.gone) {
        if (name === 'missingAssets') {
          shelf.asked += 1
          const value = JSON.stringify(!shelf.named || (shelf.takes && shelf.given) ? [] : [shelf.gone])
          if (!shelf.holds) return answer({ ok: true, value })
          shelf.holds = false
          return void (window.release = () => answer({ ok: true, value }))
        }
        if (name === 'playSounds') return answer({ ok: true, value: '[]' })
        if (name === 'soundPeaks') return answer({ ok: false, error: shelf.lost })
        if (name === 'giveAsset' && args[0] === shelf.gone) {
          shelf.given += 1
          if (shelf.refuses) return answer({ ok: false, error: shelf.refuses })
          shelf.gone = null
        }
      }
      return postMessage.call(this, message, ...rest)
    }
    // What is written on the canvas.
    const { fillText } = CanvasRenderingContext2D.prototype
    window.written = new Set()
    CanvasRenderingContext2D.prototype.fillText = function (words, ...place) {
      window.written.add(words)
      return fillText.call(this, words, ...place)
    }
  })
  const fresh = await open()
  const shelf = (change = {}, frame = fresh) => frame.evaluate((more) => ({ ...Object.assign(window.shelf, more) }), change)
  /** What is written of the sound `Tone` since the last time this was asked with `anew`. */
  const written = (frame = fresh, anew = false) => frame.evaluate((forget) => {
    const all = [...window.written].filter((words) => words.startsWith('Tone'))
    if (forget) window.written.clear()
    return all
  }, anew)
  const redo = () => page.keyboard.press(process.platform === 'darwin' ? 'Meta+Shift+z' : 'Control+Shift+z')
  const alone = [...before.slice(0, 4), 'Higher', ...before.slice(4)]
  const both = [...before.slice(0, 4), 'Tone', 'Higher', ...before.slice(4)]
  const drawn = async () => (await colour(sound, fresh)) !== (await colour(silence, fresh))
  await fresh.getByTestId('music-head').filter({ hasText: 'Lead' }).first().click({ position: { x: 60, y: 14 } })
  await drop(fresh, second, [{ name: 'Higher.wav', bytes: tone(660) }])
  await says('a sound', () => heads(fresh), alone)
  await fresh.getByTestId('music-head').filter({ hasText: 'Lead' }).first().click({ position: { x: 60, y: 14 } })
  await drop(fresh, spot, [{ name: 'Tone.wav', bytes: tone() }])
  await says('and another', () => heads(fresh), both)
  const { recordings, tracks } = await inspect()
  const refOf = ({ asset }) => asset.asset ?? asset
  const [toneOf, higherOf] = ['Tone', 'Higher'].map((name) => recordings.find((one) => one.name === name))
  await undo()
  await says('undone', () => heads(fresh), alone)
  await shelf({ gone: refOf(toneOf), lost: LOST.replace('{:?}', '"Tone"') })
  await redo()
  await says('brought back after the engine let go of its file', () => heads(fresh), both)
  await says('it is given the file again', async () => (({ gone, given }) => [gone, given])(await shelf()), [null, 1])
  await says('its shape is there again', drawn, true)
  const strip = await meter('Tone', fresh)
  await page.mouse.click(begin.x, begin.y)
  await page.keyboard.press('Space')
  await until(async () => (await strip.now()) > 0.3, true)
  step('and it is heard', (await strip.now()) > 0.3, String(await strip.now()))
  await page.keyboard.press('Space')

  // Undone while its file is on its way: the engine has no room for one the song does not name.
  await shelf({ gone: refOf(toneOf), refuses: FULL, named: false, asked: 0, given: 0 })
  await undo()
  await says('undone again', () => heads(fresh), alone)
  // The page has looked what is missing of the song without it before the song has it again.
  await fresh.waitForFunction(() => window.shelf.asked)
  await shelf({ named: true, holds: true })
  await redo()
  await fresh.waitForFunction(() => window.release)
  await says('brought back, its file is asked for', () => heads(fresh), both)
  await undo()
  await says('and undone before it is there', () => heads(fresh), alone)
  await shelf({ named: false })
  await fresh.evaluate(() => window.release())
  await says('it finds no room', async () => (await shelf()).given, 1)
  await shelf({ named: true, refuses: null })
  await written(fresh, true)
  await redo()
  await says('brought back once more, it is given the file again', async () => [await heads(fresh), ...(({ gone, given }) => [gone, given])(await shelf())], [both, null, 2])
  await says('and has its shape', drawn, true)

  await shelf({ gone: refOf(toneOf), refuses: FOREIGN.replace('{reference}', refOf(toneOf)).replace('{}', refOf(higherOf)), named: false, asked: 0, given: 0 })
  await undo()
  await says('undone after that', () => heads(fresh), alone)
  await fresh.waitForFunction(() => window.shelf.asked)
  await shelf({ named: true })
  await written(fresh, true)
  await redo()
  await says('brought back when the host has another file in its place', async () => [await heads(fresh), (await shelf()).given], [both, 1])
  for (const volume of [-1, -2, -3]) {
    await agent([{ command: 'track.set', params: { id: tracks[0].id, volume } }])
    await page.waitForTimeout(150)
  }
  await says('what was refused is not given again after every change', async () => (await shelf()).given, 1)
  await says('its clip says that it is not found', async () => (await written()).includes('Tone: sound not found'), true)
  await agent([{ command: 'instrument.change', params: { id: tracks.find((one) => one.name === 'Bass').id, kind: 'sampler', recording: toneOf.id } }])
  await fresh.getByTestId('music-head').filter({ hasText: 'Bass' }).first().click({ position: { x: 60, y: 14 } })
  await fresh.getByTestId('music-panel-sound').click()
  await says('and so does a sampler that plays it', () => fresh.getByTestId('music-sampler-sound').locator('option:checked').innerText(), 'Tone: sound not found')
  await shelf({ refuses: null })
  const status = () => page.locator('#status').innerText()
  for (let back = 0; back < 6 && (await heads(fresh)).includes('Tone'); back += 1) {
    const now = await status()
    await undo()
    await until(async () => (await status()) !== now, true)
  }
  await says('undone with all since', () => heads(fresh), alone)
  await redo()
  await says('but when it is brought back again', async () => (({ gone, given }) => [gone, given])(await shelf()), [null, 2])
  await says('and its shape is there', drawn, true)
  await written(fresh, true)
  await agent([{ command: 'track.set', params: { id: tracks[0].id, volume: -4 } }])
  await says('its clip has its name again', written, ['Tone'])

  // A file that is not as long as the song says is kept, and nobody gives it again.
  const chinese = await open('', 'zh-CN')
  await chinese.getByTestId('music-head').filter({ hasText: 'Lead' }).first().click({ position: { x: 60, y: 14 } })
  await drop(chinese, spot, [{ name: 'Tone.wav', bytes: tone() }])
  await says('a sound in Chinese', () => heads(chinese), [...before.slice(0, 4), 'Tone', ...before.slice(4)])
  const why = OTHER.replace('{:?}', '"Tone"').replace('({})', `(${toneOf.id})`).replace('{:.2}', '3.00').replace('{is}', '2.00')
  // It is given, and refused, before the page has seen the song that names it.
  await shelf({ gone: refOf(toneOf), lost: LOST.replace('{:?}', '"Tone"'), refuses: why, takes: true }, chinese)
  await undo()
  await says('undone too', () => heads(chinese), before)
  await says('its file is refused', async () => (await shelf({}, chinese)).given, 1)
  await redo()
  await says('its clip says that the file is another', async () => (await written(chinese)).includes('Tone：文件的长度与这个声音不符'), true)
  await agent([{ command: 'track.set', params: { id: (await inspect()).tracks[0].id, volume: -4 } }])
  await page.waitForTimeout(150)
  step('it is given once', (await shelf({}, chinese)).given === 1, String((await shelf({}, chinese)).given))
  await shot('recording-refused')

  // The audio thread takes a long sound between two blocks of the song: with many parts at once the next block is late.
  // Here it is slow to take one, as where the computer is busy.
  await page.addInitScript(() => {
    const Node = window.AudioWorkletNode
    if (!Node) return
    const parts = (window.parts = { sent: 0, underWay: 0, most: 0, whole: 0 })
    window.AudioWorkletNode = class extends Node {
      constructor(...given) {
        super(...given)
        const { port } = this
        const send = port.postMessage.bind(port)
        port.postMessage = (message, ...rest) => {
          if (message.part) {
            parts.sent += 1
            parts.underWay += 1
            parts.most = Math.max(parts.most, parts.underWay)
          }
          if (message.whole) parts.whole += 1
          send(message, ...rest)
        }
        let hears = null
        port.addEventListener('message', (event) => {
          if (event.data.took === undefined) return hears?.(event)
          setTimeout(() => {
            parts.underWay -= 1
            hears?.(event)
          }, 30)
        })
        port.start()
        Object.defineProperty(port, 'onmessage', { get: () => hears, set: (listener) => void (hears = listener) })
      }
    }
  })
  const long = await open()
  const handed = () => long.evaluate(() => window.parts)
  await drop(long, spot, [{ name: 'Long.wav', bytes: tone(440, 8000, 40) }])
  await says('a long sound', () => heads(long), [...before.slice(0, 4), 'Long', ...before.slice(4)])
  await long.getByTestId('music-play').click()
  await says('goes to the audio thread whole', async () => [(await handed()).whole, (await handed()).underWay], [1, 0])
  step('and no more than two parts of it at once', (await handed()).sent > 20 && (await handed()).most <= 2, JSON.stringify(await handed()))

  // A track's name has no place in time: the file begins where the song is, on a track after it.
  const named = await open()
  await letGo(named.getByTestId('music-head').filter({ hasText: 'Lead' }).first(), [{ name: 'Tone.wav', bytes: tone() }])
  await says('a file let go of on the name of a track', () => heads(named), [...before.slice(0, 4), 'Tone', ...before.slice(4)])

  const bare = await open('&assets=0')
  await drop(bare, spot, [{ name: 'Tone.wav', bytes: tone() }])
  await until(async () => (await said(bare)).length > 0, true)
  step('a host that keeps nothing: refused, and told why', (await said(bare)).some((text) => text.includes('attachments')) && (await heads(bare)).length === before.length, (await said(bare)).join(' | '))
  const refused = await agent([{ command: 'recording.add', params: { name: 'Tone', data: Buffer.from(tone()).toString('base64') } }]).then(() => 'added', String)
  step('and so is an agent that gives a file by its bytes', refused.includes('Nothing was added') && !(await inspect()).recordings?.length, refused)
}, { args: ['--autoplay-policy=no-user-gesture-required'] })
