// A song from nothing, by hand: node tests/write.mjs [chromium|webkit].
// A new song offers a sound to start with. Eight bars of drums and of a tune are drawn, heard in the
// editor's own words, and exported as a WAV file that is as long as they are and not silent.
import { newSong, withEditor } from './editor.mjs'

await withEditor(
  async ({ page, kit, at, drag, clips, says, step, shot }) => {
    // What a click adds is there a moment later: nothing is clicked by its place before it is.
    // The rows from the top, of which the master is the last.
    const heads = () => kit.locator('.music-head-name').allInnerTexts()
    const drawn = async () => Number(await kit.getByTestId('music-notes-grid').getAttribute('data-count'))
    const struck = () => kit.locator('.music-step[aria-pressed="true"]').count()
    await kit.getByTestId('music-empty').waitFor()
    await shot('empty')
    await kit.getByTestId('music-empty-drums').click()
    await says('a first track with a pattern to write', clips, ['Drums, from 1.1 to 5.1'])

    // Bass drum on every beat, snare on two and four, in steps of a sixteenth.
    for (const [pitch, places] of [[36, [0, 1, 2, 3]], [38, [1, 3]]]) for (const place of places) await kit.getByTestId(`music-steps-${pitch}-${place * 4}`).click()
    await says('six steps are struck', struck, 6)
    await shot('steps')
    await drag(await at(16, 0), await at(32, 0), { beside: -3 })
    await says('eight bars of it', clips, ['Drums, from 1.1 to 9.1'])

    await kit.getByTestId('music-add-track').click()
    await kit.getByTestId('music-add-electricPiano').click()
    await says('the new track has its row', heads, ['Drums', 'Electric Piano', 'Master'])
    const row = await at(1, 1)
    await page.mouse.dblclick(row.x, row.y)
    await says('a pattern on the new track', clips, ['Electric Piano, from 1.1 to 5.1'])
    await kit.getByTestId('music-notes-tool-pencil').click()
    const grid = await kit.getByTestId('music-notes-scroll').boundingBox()
    for (const [across, down] of [[0.15, 0.6], [0.35, 0.45], [0.55, 0.3], [0.75, 0.5]]) await page.mouse.click(grid.x + grid.width * across, grid.y + grid.height * down)
    await says('four notes of a tune are drawn', drawn, 4)
    await kit.getByTestId('music-notes-tool-select').click()
    await drag(await at(16, 1), await at(32, 1), { beside: -3 })
    await says('eight bars of the tune', clips, ['Electric Piano, from 1.1 to 9.1'])
    await says('the song is eight bars', async () => (await kit.getByTestId('music-facts').innerText()).replace(/\s+/g, ' ').trim(), '0:16 · 8 bars 2 tracks')
    await shot('written')

    await kit.locator('.kui-app').first().focus()
    await page.keyboard.press('ControlOrMeta+Shift+KeyE')
    await kit.getByTestId('music-export-dialog').waitFor()
    await kit.getByTestId('music-export-dialog-export').click()
    await kit.getByTestId('music-export-dialog').waitFor({ state: 'hidden', timeout: 60000 })
    const file = await page.evaluate(() => {
      const [path, held] = [...window.devHost.files].find(([name]) => name.endsWith('.wav')) ?? []
      if (!path) return null
      const bytes = held.bytes instanceof Uint8Array ? held.bytes : new Uint8Array(held.bytes)
      const loud = bytes.subarray(1000).filter((byte) => byte !== 0 && byte !== 255).length / bytes.length
      return { size: bytes.length, loud }
    })
    // 24 bits, two channels, 48,000 a second: 16 seconds and what rings on.
    const seconds = file ? file.size / (48000 * 6) : 0
    step('exported', file !== null && seconds >= 16 && seconds < 24 && file.loud > 0.2, file ? `${seconds.toFixed(1)} s` : 'no file')
  },
  { song: await newSong() },
)
