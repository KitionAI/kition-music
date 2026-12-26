// The notes by hand, on the sample song's drums: node tests/notes.mjs [chromium|webkit].
// In the piano roll notes are drawn, moved, made longer, copied, hit softer, muted, put on the grid and
// deleted; in the steps they are set, painted and hit softer; a clip gets a pattern of its own. Every
// gesture is one step to undo. What is drawn, and a key that is pressed, is heard, and the roll keeps
// the playhead in sight. When an agent changes a note a person is dragging, the drag ends and the agent's
// change stays. One cell of the steps is always the one the Tab key goes to.
import { QUARTER, withEditor } from './editor.mjs'

await withEditor(
  async ({ page, kit, at, drag, chooseTrack, clips, says, step, agent, inspect, meter, shot, until }) => {
    const undo = () => page.keyboard.press('ControlOrMeta+z')
    const grid = kit.getByTestId('music-notes-grid')
    const scroller = kit.getByTestId('music-notes-scroll')
    const count = async () => Number(await grid.getAttribute('data-count'))
    /** Notes as `41 at 1.5 for 0.25`: the pitch, and quarter notes in the pattern. */
    const words = (all, quarter) => all.map(({ dataset }) => `${dataset.pitch} at ${dataset.start / quarter} for ${dataset.duration / quarter}`)
    const chosen = () => kit.locator('[data-note][data-selected="true"]').evaluateAll(words, QUARTER)
    const all = () => kit.locator('[data-note]').evaluateAll(words, QUARTER)
    const value = (name) => () => kit.locator('[data-note][data-selected="true"]').first().getAttribute(`data-${name}`)
    /** The point of a place (in quarter notes) and a pitch of the roll. */
    const place = async (quarters, pitch) => {
      const box = await grid.boundingBox()
      const { scale, row, left, top } = await scroller.evaluate((element) => ({ scale: Number(element.dataset.scale), row: Number(element.dataset.row), left: element.scrollLeft, top: element.scrollTop }))
      return { x: box.x + quarters * QUARTER * scale - left, y: box.y + (127.5 - pitch) * row - top }
    }
    /** The highest the drums' level gets from when `act` begins to a little after it, when they were silent before. */
    const heard = async (act) => {
      const drums = await meter('Drums')
      step('it was silent before', drums.quiet < 0.01, `${drums.quiet}`)
      await act()
      await page.waitForTimeout(500)
      return drums.most()
    }

    await says('the first pattern is shown', count, 10)
    const before = await all()
    const back = (name) => says(name, all, before)

    const empty = await place(1.6, 41)
    const drawn = await heard(() => page.mouse.dblclick(empty.x, empty.y))
    await says('draw with a double click', chosen, ['41 at 1.5 for 0.25'])
    step('what is drawn is heard', drawn > 0.1, `${drawn}`)

    await drag(await place(1.6, 41), await place(2.6, 39))
    await says('move it', chosen, ['39 at 2.5 for 0.25'])
    await undo()
    await says('undo the move', chosen, ['41 at 1.5 for 0.25'])

    await drag(await place(1.75, 41), await place(2.75, 41), { beside: -2 })
    await says('make it longer', chosen, ['41 at 1.5 for 1.25'])
    await undo()
    await says('undo the length', chosen, ['41 at 1.5 for 0.25'])

    await drag(await place(1.6, 41), await place(3.6, 39), { key: 'Alt' })
    await says('copy it', async () => [await count(), ...(await chosen())], [12, '39 at 3.5 for 0.25'])
    await undo()
    await says('undo the copy', count, 11)

    // Held after the press, or it would choose; then the grid is not kept to.
    const free = [await place(1.6, 41), await place(1.7, 41)]
    await page.mouse.click(free[0].x, free[0].y)
    await page.mouse.move(free[0].x, free[0].y)
    await page.mouse.down()
    await page.keyboard.down('Meta')
    await page.mouse.move(free[1].x, free[1].y, { steps: 4 })
    await page.mouse.up()
    await page.keyboard.up('Meta')
    const tenths = async () => Math.round((Number(await value('start')()) / QUARTER) * 10) / 10
    await says('move it off the grid', tenths, 1.6)
    const said = () => kit.locator('[data-note][data-selected="true"]').first().getAttribute('aria-label')
    await until(async () => (await said()).includes('+'), true)
    step('its place inside the beat is said', /, 1\.2 \+ 0\.[56]\d*, /.test(await said()), await said())
    await kit.getByTestId('music-notes-quantize').click()
    await says('put it on the grid', chosen, ['41 at 1.5 for 0.25'])
    await undo()
    await says('undo the grid', tenths, 1.6)
    await undo()
    await says('undo that move', chosen, ['41 at 1.5 for 0.25'])

    const lane = await kit.getByTestId('music-notes-velocity').boundingBox()
    const bar = (await place(1.5, 41)).x + 1
    await drag({ x: bar, y: lane.y + 20 }, { x: bar, y: lane.y + 8 + (lane.height - 8) / 2 })
    const softer = async () => Math.round(Number(await value('velocity')()) * 10) / 10
    await says('hit it softer', softer, 0.5)
    await undo()
    await says('undo the velocity', softer, 0.8)

    const played = async () => `${await value('start')()} ${await value('velocity')()}`
    const exact = await played()
    /** Every note but the chosen one, by its id, with all there is to hear of it. */
    const others = () => kit.locator('[data-note]').evaluateAll((all) => all.filter(({ dataset }) => dataset.selected !== 'true').map(({ dataset: { note, start, duration, pitch, velocity, muted } }) => [note, start, duration, pitch, velocity, muted].join(' ')).sort())
    const rest = await others()
    await kit.getByTestId('music-notes-humanize').click()
    await until(async () => (await played()) !== exact, true)
    step('play it less evenly', (await played()) !== exact, `${exact} -> ${await played()}`)
    await says('and only it', count, 11)
    step('the ten others are as they were', rest.length === 10 && JSON.stringify(await others()) === JSON.stringify(rest))
    await undo()
    await says('undo that', played, exact)

    const note = await place(1.6, 41)
    await page.mouse.click(note.x, note.y, { button: 'right' })
    await shot('notes-menu')
    await kit.getByTestId('music-notes-menu-mute').click()
    await says('mute it from the menu', value('muted'), 'true')
    await undo()
    await says('undo the mute', value('muted'), 'false')

    await grid.focus()
    await page.keyboard.press('Backspace')
    await back('delete it')
    await undo()
    await says('undo the deletion', count, 11)
    await undo()
    await back('undo the note')

    await kit.getByTestId('music-notes-tool-pencil').click()
    await drag(await place(1.05, 41), await place(1.95, 41))
    await says('draw a longer one with the pencil', chosen, ['41 at 1 for 1'])
    await kit.getByTestId('music-notes-tool-select').click()
    await undo()
    await back('undo the pencil')

    // An agent changes notes while the person holds the button.
    const { patterns, tracks } = await inspect()
    const [beat, bass] = [patterns.find((pattern) => pattern.name === 'Light beat').id, tracks.find((track) => track.name === 'Bass').id]
    const [{ ids: [own] }] = await agent([{ command: 'note.add', params: { pattern: beat, notes: [{ start: 1.5 * QUARTER, duration: QUARTER / 4, pitch: 41, velocity: 0.8 }] } }])
    const itself = () => kit.locator(`[data-note="${own}"]`).evaluateAll(words, QUARTER)
    const loud = () => kit.locator(`[data-note="${own}"]`).getAttribute('data-velocity')
    const sets = (values) => agent([{ command: 'note.set', params: { notes: [{ id: own, ...values }] } }])
    const meanwhile = async (from, to, act) => {
      await page.mouse.move(from.x, from.y)
      await page.mouse.down()
      await page.mouse.move(to.x, to.y, { steps: 6 })
      await act()
      await page.waitForTimeout(200)
      await page.mouse.up()
      await page.waitForTimeout(200)
    }
    await says('a note of an agent', itself, ['41 at 1.5 for 0.25'])
    const [ends, later] = [await place(1.75, 41), await place(2.75, 41)]
    await meanwhile({ x: ends.x - 2, y: ends.y }, { x: later.x - 2, y: later.y }, () => sets({ duration: 2 * QUARTER }))
    await says('its length is the one the agent gave it, not the one of the drag', itself, ['41 at 1.5 for 2'])
    await sets({ duration: QUARTER / 4 })
    await says('and is put back', itself, ['41 at 1.5 for 0.25'])
    await meanwhile(await place(1.6, 41), await place(2.6, 41), () => agent([{ command: 'track.set', params: { id: bass, volume: -7 } }]))
    await says('a change of a track leaves a drag alone', itself, ['41 at 2.5 for 0.25'])
    await undo()
    await says('one step to undo', itself, ['41 at 1.5 for 0.25'])
    // Of the note itself, too, what the drag has nothing to do with: both are in the song.
    const both = async () => [await itself(), await loud()]
    await meanwhile({ x: ends.x - 2, y: ends.y }, { x: later.x - 2, y: later.y }, () => sets({ velocity: 0.6 }))
    await says('a note an agent hits softer is made longer all the same', both, [['41 at 1.5 for 1.25'], '0.6'])
    await undo()
    await says('back where it was', itself, ['41 at 1.5 for 0.25'])
    await meanwhile(await place(1.6, 41), await place(2.6, 39), () => sets({ velocity: 0.7 }))
    await says('and moved', both, [['39 at 2.5 for 0.25'], '0.7'])
    await undo()
    await says('back where it was', itself, ['41 at 1.5 for 0.25'])
    await page.keyboard.down('Alt')
    await meanwhile(await place(1.6, 41), await place(3.6, 39), () => sets({ velocity: 0.5 }))
    await page.keyboard.up('Alt')
    await says('a copy is one of the note as it is now', async () => [await chosen(), await value('velocity')()], [['39 at 3.5 for 0.25'], '0.5'])
    await undo()
    await sets({ velocity: 0.8 })
    await says('as loud as before', both, [['41 at 1.5 for 0.25'], '0.8'])
    await meanwhile({ x: bar, y: lane.y + 20 }, { x: bar, y: lane.y + 8 + (lane.height - 8) / 2 }, () => sets({ duration: QUARTER / 2 }))
    await says('and one it makes longer is hit softer', async () => [await itself(), Math.round(Number(await loud()) * 10) / 10], [['41 at 1.5 for 0.5'], 0.5])
    await undo()
    await sets({ velocity: 0.8, duration: QUARTER / 4 })
    await says('as before', both, [['41 at 1.5 for 0.25'], '0.8'])
    await meanwhile({ x: bar, y: lane.y + 20 }, { x: bar, y: lane.y + 8 + (lane.height - 8) / 2 }, () => sets({ velocity: 0.3 }))
    await says('its velocity is the one of the agent', loud, '0.3')
    await agent([{ command: 'edit.delete', params: { ids: [own] } }])
    await back('without it')

    const key = await kit.getByTestId('music-notes-keys').boundingBox()
    const pressed = await heard(async () => {
      await page.mouse.move(key.x + 20, (await place(0, 36)).y)
      await page.mouse.down()
      await page.waitForTimeout(200)
      await page.mouse.up()
    })
    step('a key is heard', pressed > 0.1, `${pressed}`)

    const box = await grid.boundingBox()
    const from = await scroller.evaluate((element) => element.scrollTop)
    await page.mouse.move(box.x + 40, box.y + 60)
    await page.mouse.down()
    await page.mouse.move(box.x + 80, box.y + box.height + 40, { steps: 4 })
    await page.waitForTimeout(300)
    step('a drag past the edge scrolls', (await scroller.evaluate((element) => element.scrollTop)) > from)
    await page.keyboard.press('Escape')
    await page.mouse.up()
    await kit.getByTestId('music-notes-rows-higher').click()
    await says('higher rows', () => scroller.getAttribute('data-row'), '19')

    for (let more = 0; more < 3; more += 1) await kit.getByTestId('music-notes-zoom-in').click()
    await scroller.evaluate((element) => element.scrollTo({ left: 0 }))
    const ruler = await kit.getByTestId('music-notes-ruler').boundingBox()
    await page.mouse.click(ruler.x + 2, ruler.y + 10)
    await says('go to the start of the clip', () => kit.getByTestId('music-place-bars').innerText(), '5.1')
    await kit.getByTestId('music-play').click()
    await says('the roll goes on with the song', () => scroller.evaluate((element) => element.scrollLeft > 0), true)
    await kit.getByTestId('music-play').click()
    await kit.getByTestId('music-notes-zoom-fit').click()

    await kit.locator('.music-lower-head').getByText('Steps', { exact: true }).click()
    const steps = kit.getByTestId('music-steps-grid')
    const held = async () => Number(await steps.getAttribute('data-count'))
    const cell = (column) => kit.getByTestId(`music-steps-41-${column}`)
    const middle = async (column) => {
      const { x, y, width, height } = await cell(column).boundingBox()
      return { x: x + width / 2, y: y + height / 2 }
    }
    await cell(3).click()
    await says('set a step', async () => [await held(), await cell(3).getAttribute('aria-pressed')], [11, 'true'])
    await cell(3).click()
    await says('clear it', async () => [await held(), await cell(3).getAttribute('aria-pressed')], [10, 'false'])

    await drag(await middle(0), await middle(9))
    await says('paint ten steps', held, 20)
    await shot('steps-painted')
    const first = await middle(0)
    await drag(first, { x: first.x, y: first.y + 36 }, { key: 'Alt' })
    await says('hit one softer', () => cell(0).getAttribute('data-velocity'), '0.5')
    await undo()
    await says('undo the velocity of a step', () => cell(0).getAttribute('data-velocity'), '0.8')
    await undo()
    await says('undo the painting', held, 10)
    await cell(0).focus()
    await page.keyboard.press('Space')
    await says('set a step with the keys', held, 11)
    await undo()
    await says('undo it', held, 10)

    // The same in the steps: one that is cleared, and one that is set.
    const adds = (column) => agent([{ command: 'note.add', params: { pattern: beat, notes: [{ start: (column * QUARTER) / 4, duration: QUARTER / 4, pitch: 41, velocity: 0.8 }] } }])
    const on = (column) => cell(column).getAttribute('aria-pressed')
    const [{ ids: [moved] }] = await adds(3)
    await says('a step of an agent', () => on(3), 'true')
    const third = await middle(3)
    await meanwhile(third, third, () => agent([{ command: 'note.move', params: { ids: [moved], startBy: QUARTER / 2 } }]))
    await says('a step an agent moved away is not cleared', async () => [await held(), await on(3), await on(5)], [11, 'false', 'true'])
    const eighth = await middle(8)
    let set = []
    await meanwhile(eighth, eighth, async () => {
      set = (await adds(8))[0].ids
    })
    await says('and one it has set is not set twice', async () => [await held(), await on(8)], [12, 'true'])
    await agent([{ command: 'edit.delete', params: { ids: [moved, ...set] } }])
    await says('without them', held, 10)
    const [{ ids: [louder] }] = await adds(3)
    await says('another step of an agent', () => on(3), 'true')
    await meanwhile(third, third, () => agent([{ command: 'note.set', params: { notes: [{ id: louder, velocity: 0.4 }] } }]))
    await says('a step it hits softer is cleared all the same', async () => [await held(), await on(3)], [10, 'false'])

    // One cell is where the Tab key goes, whatever the grid and however far the steps are scrolled.
    const reached = () => steps.locator('[tabindex="0"]').count()
    const snap = kit.getByTestId('music-grid')
    await cell(0).focus()
    for (let column = 0; column < 15; column += 1) await page.keyboard.press('Alt+ArrowRight')
    await says('the last step has the keys', () => kit.evaluate(() => document.activeElement?.dataset.testid?.endsWith('-15')), true)
    await snap.selectOption(String(QUARTER))
    await says('there are fewer steps now', () => steps.getAttribute('data-columns'), '4')
    await says('and one the Tab key goes to', reached, 1)
    await chooseTrack('Lead')
    await kit.locator('[data-clip]').first().evaluate((clip) => clip.click())
    await snap.selectOption(String(QUARTER / 8))
    await says('a long pattern in small steps', () => steps.getAttribute('data-columns'), '128')
    await steps.locator('[tabindex="0"]').focus()
    await kit.getByTestId('music-steps-scroll').evaluate((element) => element.scrollTo({ left: element.scrollWidth }))
    await page.waitForTimeout(200)
    await says('scrolled to its end, one still is', reached, 1)
    await page.keyboard.press('Alt+ArrowRight')
    await says('and the keys go on from it', () => kit.evaluate(() => document.activeElement?.dataset.testid?.endsWith('-1')), true)
    await snap.selectOption(String(QUARTER / 4))
    await chooseTrack('Drums')
    await kit.locator('[data-clip]').first().evaluate((clip) => clip.click())
    await kit.locator('.music-lower-head').getByText('Notes', { exact: true }).click()

    await drag(await at(18, 0), await at(82, 0), { key: 'Alt' })
    await says('a second clip of the pattern', clips, ['Light beat, from 5.1 to 13.1', 'Full beat, from 13.1 to 21.1', 'Light beat, from 21.1 to 29.1'])
    const copy = await at(82, 0)
    await page.mouse.click(copy.x, copy.y)
    const name = () => kit.getByTestId('music-notes-name').innerText()
    await says('how many clips an edit changes', () => kit.getByTestId('music-notes-shared').innerText(), 'In 2 clips')
    await kit.getByTestId('music-notes-unique').click()
    await says('a pattern of its own', async () => [await name(), await count(), await kit.getByTestId('music-notes-shared').count()], ['Light beat copy', 10, 0])
    await undo()
    await says('undo that', name, 'Light beat')
    await says('nothing failed', () => kit.locator('.music-failure').count(), 0)
  },
  { args: ['--autoplay-policy=no-user-gesture-required'] },
)
