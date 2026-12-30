// MIDI files, into an empty song: node tests/import.mjs [chromium|webkit].
// File > Import asks for a MIDI file and adds its tracks as one step to undo; when none is chosen nothing
// happens and nothing is said. A MIDI file that is let go of over the arrangement or beside it comes in the
// same way, together with sounds. One whose tempos no song can have is not refused whole: the person may
// have its notes without them. What is no MIDI file is told by its name.
import { readFileSync } from 'node:fs'
import { newSong, withEditor } from './editor.mjs'

// The editor finds the choice by the engine's own words; only in one of the two there would be none.
const ADVICE = '`tempos: false`'
for (const file of ['crates/engine/model/src/midi.rs', 'web/src/recordings/MidiImport.tsx']) {
  if (!readFileSync(new URL(`../../${file}`, import.meta.url), 'utf8').includes(ADVICE)) throw new Error(`${file} does not say ${ADVICE}`)
}

/** A MIDI file of one track: four quarter notes from the second bar of 4/4 on, at `bpm`. */
function tune(name, bpm) {
  const text = (kind, words) => [0, 0xff, kind, words.length, ...Buffer.from(words)]
  const micros = Math.round(60_000_000 / bpm)
  const chunk = (id, data) => [...Buffer.from(id), ...[24, 16, 8, 0].map((shift) => (data.length >> shift) & 255), ...data]
  const end = [0, 0xff, 0x2f, 0]
  const tempo = [0, 0xff, 0x51, 3, (micros >> 16) & 255, (micros >> 8) & 255, micros & 255]
  // 96 parts of a quarter note; a bar is 384 of them, 0x83 0x00 as a file writes it.
  const notes = [60, 64, 67, 72].flatMap((pitch, at) => [...(at ? [0] : [0x83, 0]), 0x90, pitch, 100, 96, 0x80, pitch, 0])
  return [...chunk('MThd', [0, 1, 0, 2, 0, 96]), ...chunk('MTrk', [...tempo, ...end]), ...chunk('MTrk', [...text(3, name), 0, 0xc0, 0, ...notes, ...end])]
}

/** A moment of silence as a WAV file. */
function silence() {
  const wav = Buffer.alloc(44 + 1600)
  wav.write('RIFF', 0)
  wav.writeUInt32LE(36 + 1600, 4)
  wav.write('WAVEfmt ', 8)
  for (const [at, value] of [[16, 16], [24, 44_100], [28, 88_200], [40, 1600]]) wav.writeUInt32LE(value, at)
  for (const [at, value] of [[20, 1], [22, 1], [32, 2], [34, 16]]) wav.writeUInt16LE(value, at)
  wav.write('data', 36)
  return [...wav]
}

await withEditor(
  async ({ page, kit, clips, says, step, until, inspect, shot }) => {
    const heads = () => kit.locator('.music-head-name').allInnerTexts()
    const toasts = () => kit.locator('.kui-toast').allInnerTexts()
    const undo = async () => {
      await kit.locator('.kui-app').first().focus()
      await page.keyboard.press('ControlOrMeta+z')
    }
    const bpm = async () => (await inspect()).tempos.map((tempo) => tempo.bpm)
    const picks = () => page.evaluate(() => window.devHost.hostPicks)
    /** File > Import, where the person chooses `answer` of the workspace, or nothing. */
    const choose = async (answer) => {
      const before = (await picks()).length
      await page.evaluate((path) => window.devHost.scriptHostPick(path), answer)
      await kit.locator('.kui-frame-top [data-kit-ui-id="menu:File"]').first().click()
      await kit.locator('.kui-popover [data-kit-ui-id="command:file.import"]').first().click()
      await until(async () => (await picks()).length, before + 1)
    }
    /** Lets go of files over what `place` finds, as a person who drags them in. */
    const drop = (place, files) =>
      kit.locator(place).first().evaluate((element, all) => {
        const data = new DataTransfer()
        for (const { name, bytes } of all) data.items.add(new File([new Uint8Array(bytes)], name))
        const { left, top, width, height } = element.getBoundingClientRect()
        const about = { bubbles: true, cancelable: true, dataTransfer: data, clientX: left + width / 2, clientY: top + height - 4 }
        for (const kind of ['dragover', 'drop']) element.dispatchEvent(new DragEvent(kind, about))
      }, files)
    await page.evaluate((files) => {
      for (const [path, bytes] of files) window.devHost.files.set(path, { bytes: new Uint8Array(bytes), version: 1 })
    }, [['Tune.mid', tune('Tune', 90)], ['Fast.midi', tune('Fast', 500)], ['Words.mid', [104, 105]]])

    await choose('Tune.mid')
    await says('File > Import adds the tracks of a MIDI file', heads, ['Tune', 'Master'])
    step('it asks for one', JSON.stringify((await picks()).at(-1).accept) === '["mid","midi"]', JSON.stringify((await picks()).at(-1)))
    await says('its notes are where the file has them', clips, ['Tune, from 2.1 to 3.1'])
    await says('an empty song takes its tempo', bpm, [90])
    await shot('import')
    await undo()
    await says('one step to undo', heads, ['Master'])

    await choose(null)
    await page.waitForTimeout(300)
    step('no file chosen, nothing said', (await toasts()).length === 0 && (await heads()).length === 1, (await toasts()).join(' | '))

    await drop('[data-testid="music-canvas"]', [{ name: 'Tune.MID', bytes: tune('Dropped', 90) }])
    await says('one is let go of over the arrangement', heads, ['Dropped', 'Master'])
    await drop('.music-body', [{ name: 'Tune.midi', bytes: tune('Beside', 90) }, { name: 'Quiet.wav', bytes: silence() }])
    await says('and beside it, with a sound', async () => (await heads()).sort(), ['Beside', 'Dropped', 'Master', 'Quiet'])
    step('with nothing refused', (await toasts()).length === 0, (await toasts()).join(' | '))
    for (let steps = 0; steps < 3; steps += 1) await undo()
    await says('three steps to undo', heads, ['Master'])

    // A tempo no song has, in an empty song, which would take it.
    const ask = kit.getByTestId('music-import-notes')
    await choose('Fast.midi')
    await ask.waitFor()
    step('the choice names the file', (await ask.innerText()).includes('Fast.midi'), await ask.innerText())
    await shot('import-notes')
    await page.keyboard.press('Escape')
    await ask.waitFor({ state: 'hidden' })
    step('nothing is added when it is declined', (await heads()).length === 1 && (await toasts()).length === 0, (await toasts()).join(' | '))
    const before = await bpm()
    await choose('Fast.midi')
    await ask.getByRole('button', { name: 'Import Notes Only' }).click()
    await says('its notes come in alone', heads, ['Fast', 'Master'])
    await says('at the tempo of the song', bpm, before)

    await choose('Words.mid')
    await says('what is no MIDI file is told', async () => (await toasts()).some((text) => text.includes('Words.mid')), true)
  },
  { song: await newSong() },
)
