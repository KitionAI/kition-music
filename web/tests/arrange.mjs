// The arrangement by hand, on the sample song: node tests/arrange.mjs [chromium|webkit].
// Clips are moved, copied, made longer, cut, muted and deleted; a pattern is made on an empty place;
// sections and tracks are named, added and removed; the loop is drawn. Every gesture is one step to undo.
// When an agent changes what a person is dragging, the drag ends and the agent's change stays.
import { QUARTER, withEditor } from './editor.mjs'

await withEditor(async ({ page, kit, at, drag, chooseTrack, clips, says, step, agent, inspect, shot }) => {
  const undo = () => page.keyboard.press(process.platform === 'darwin' ? 'Meta+z' : 'Control+z')
  const heads = () => kit.locator('.music-head-name').allInnerTexts()
  const pressed = (testId) => kit.getByTestId(testId).first().getAttribute('aria-pressed')
  const DRUMS = ['Light beat, from 5.1 to 13.1', 'Full beat, from 13.1 to 21.1']
  const TUNE = ['Tune, from 13.1 to 21.1']
  await shot('arrange')

  await chooseTrack('Lead')
  await says('clips', clips, TUNE)
  await drag(await at(60, 3), await at(44, 3))
  await says('move a clip', clips, ['Tune, from 9.1 to 17.1'])
  await undo()
  await says('undo the move', clips, TUNE)

  await drag(await at(60, 3), await at(28, 3), { key: 'Alt' })
  await says('copy a clip', clips, ['Tune, from 5.1 to 13.1', ...TUNE])
  await undo()
  await says('undo the copy', clips, TUNE)

  await drag(await at(80, 3), await at(88, 3), { beside: -3 })
  await says('make a clip longer', clips, ['Tune, from 13.1 to 23.1'])
  await drag(await at(48, 3), await at(52, 3), { beside: 3 })
  await says('start a clip later', clips, ['Tune, from 14.1 to 23.1'])
  await undo()
  await undo()
  await says('undo both', clips, TUNE)

  // Onto the clip of another track it would lie over: it stays where it is.
  await drag(await at(60, 3), await at(60, 2))
  await says('refuse to lie over another', clips, TUNE)

  await chooseTrack('Drums')
  await says('clips of the drums', clips, DRUMS)
  await drag(await at(30, 0), await at(6, 0))
  await says('move the first alone', clips, ['Light beat, from 1.1 to 9.1', DRUMS[1]])
  await undo()
  await says('undo it', clips, DRUMS)

  // Both at once, with a frame around them.
  await drag(await at(14, 0), { ...(await at(83, 0)), y: (await at(0, 0)).y + 5 })
  await says('chosen with a frame', () => kit.locator('.music-unseen button[aria-pressed="true"]').count(), 2)
  await page.keyboard.press('Backspace')
  await says('delete them', clips, [])
  await undo()
  await says('undo the deletion', clips, DRUMS)

  const ruler = await at(28, -2)
  await page.mouse.click(ruler.x, ruler.y)
  await says('go to a bar', () => kit.getByTestId('music-place-bars').innerText(), '8.1')
  const beat = await at(26, 0)
  await page.mouse.click(beat.x, beat.y)
  await page.keyboard.press('s')
  await says('cut at the playhead', clips, ['Light beat, from 5.1 to 8.1', 'Light beat, from 8.1 to 13.1', DRUMS[1]])
  await undo()
  await says('undo the cut', clips, DRUMS)

  await chooseTrack('Lead')
  const empty = await at(9, 3)
  await page.mouse.dblclick(empty.x, empty.y)
  await says('a pattern on an empty place', clips, ['Lead, from 3.1 to 7.1', ...TUNE])
  await undo()
  await says('undo the pattern', clips, TUNE)

  await drag(await at(48, -2), await at(80, -2))
  await says('draw a loop', () => pressed('music-loop'), 'true')

  const verse = await at(40, -1)
  await page.mouse.dblclick(verse.x, verse.y)
  await kit.getByTestId('music-rename').fill('First verse')
  await page.keyboard.press('Enter')
  await page.mouse.click(verse.x, verse.y, { button: 'right' })
  await kit.getByTestId('music-section-rename').click()
  await says('rename a section', () => kit.getByTestId('music-rename').inputValue(), 'First verse')
  await page.keyboard.press('Escape')
  await undo()

  await kit.getByTestId('music-add-track').click()
  await kit.getByTestId('music-add-submix').click()
  await says('add a submix', async () => (await heads()).length, 7)
  await undo()
  await says('undo the submix', async () => (await heads()).length, 6)

  await chooseTrack('Bass')
  await kit.getByTestId('music-head').filter({ hasText: 'Bass' }).getByTestId('music-head-mute').click()
  await says('mute a track', () => kit.getByTestId('music-head').filter({ hasText: 'Bass' }).getByTestId('music-head-mute').getAttribute('aria-pressed'), 'true')
  await undo()
  const line = await at(40, 1)
  await page.mouse.click(line.x, line.y, { button: 'right' })
  await kit.getByTestId('music-clip-unique').waitFor()
  step('the menu of a clip', (await kit.getByTestId('music-clip-unique').isDisabled()) && (await kit.getByTestId('music-clip-delete').isEnabled()))
  await shot('clip-menu')

  // The keys belong to the menu while it is open.
  await chooseTrack('Bass')
  const bass = await clips()
  await page.mouse.click(line.x, line.y, { button: 'right' })
  await kit.getByTestId('music-clip-level').waitFor()
  for (const key of ['ArrowRight', 's', 'Delete']) await page.keyboard.press(key)
  await page.keyboard.press('Escape')
  await page.keyboard.press('Escape')
  await says('keys in a menu leave the clip', clips, bass)
  await page.mouse.click(line.x, line.y, { button: 'right' })
  await kit.getByTestId('music-clip-level').click()
  const gain = kit.locator('.music-menu-fields input').first()
  await gain.click()
  for (const key of ['ArrowUp', 'ArrowLeft', 'ArrowUp']) await page.keyboard.press(key)
  const louder = async () => (await inspect()).tracks.find((track) => track.name === 'Bass').clips.map((clip) => clip.gain ?? 0)
  await says('a field in it keeps its keys', async () => [await louder(), await gain.evaluate((input) => input === document.activeElement)], [[1], true])
  for (let open = 0; open < 3; open += 1) await page.keyboard.press('Escape')
  await undo()
  await undo()
  await says('undo both steps', louder, [0])

  // A clip of its own from the menu is what the notes below are of, and stays so when that is undone.
  const count = () => kit.getByTestId('music-notes-shared').count()
  await chooseTrack('Lead')
  await drag(await at(60, 3), await at(28, 3), { key: 'Alt' })
  const copy = await at(28, 3)
  await says('a copy shares its pattern', count, 1)
  await page.mouse.click(copy.x, copy.y, { button: 'right' })
  await kit.getByTestId('music-clip-unique').click()
  await says('its own pattern is shown', count, 0)
  await undo()
  await says('undone, the shared one is', count, 1)
  await says('of the same clip', () => kit.getByTestId('music-notes-name').innerText(), 'Tune')

  // The menu of a clip is about the clip, also when notes were chosen before.
  const grid = kit.getByTestId('music-notes-grid')
  await grid.click({ position: { x: 2, y: 2 } })
  await page.keyboard.press('ControlOrMeta+a')
  await says('notes are chosen', async () => (await kit.locator('[data-note][data-selected="true"]').count()) > 1, true)
  const notes = await grid.getAttribute('data-count')
  await page.mouse.click(copy.x, copy.y, { button: 'right' })
  await kit.getByTestId('music-clip-delete').click()
  await says('the clip is deleted, not the notes', async () => [await clips(), await grid.getAttribute('data-count')], [TUNE, notes])

  // An agent changes the song while the person holds the button.
  const { tracks, sections } = await inspect()
  const [tune, bassTrack, part] = [tracks.find((track) => track.name === 'Lead').clips[0].id, tracks.find((track) => track.name === 'Bass').id, sections.find((section) => section.name === 'Verse').id]
  const meanwhile = async (from, to, act, { beside = 0, on } = {}) => {
    await page.mouse.move(from.x + beside, from.y)
    await page.mouse.down()
    await page.mouse.move(to.x + beside, to.y, { steps: 6 })
    await act()
    if (on) await page.mouse.move(on.x + beside, on.y, { steps: 2 })
    await page.mouse.up()
    await page.waitForTimeout(200)
  }
  const EARLIER = ['Tune, from 9.1 to 17.1']
  const lead = async () => (await inspect()).tracks.find((track) => track.name === 'Lead').clips
  const sets = (params) => agent([{ command: 'clip.set', params: { id: tune, ...params } }])
  // What the drag has nothing to do with is no reason to end it, and stays as the agent made it.
  await meanwhile(await at(80, 3), await at(88, 3), async () => {
    await sets({ gain: -3 })
    await page.waitForTimeout(200)
  }, { beside: -3 })
  await says('a clip an agent makes softer is made longer all the same', async () => [await clips(), (await lead())[0].gain], [['Tune, from 13.1 to 23.1'], -3])
  await undo()
  await says('back where it was', clips, TUNE)
  await meanwhile(await at(60, 3), await at(44, 3), async () => {
    await sets({ gain: -6, fadeIn: QUARTER })
    await page.waitForTimeout(200)
  })
  await says('and moved', async () => [await clips(), (await lead())[0].gain], [EARLIER, -6])
  await undo()
  await says('back where it was', clips, TUNE)
  await page.keyboard.down('Alt')
  await meanwhile(await at(60, 3), await at(28, 3), async () => {
    await sets({ gain: -9, fadeIn: 0 })
    await page.waitForTimeout(200)
  })
  await page.keyboard.up('Alt')
  await says('a copy is one of the clip as it is now', async () => (await lead()).map(({ start, gain, fadeIn = 0 }) => [start / QUARTER, gain, fadeIn]), [[16, -9, 0], [48, -9, 0]])
  await undo()
  await sets({ gain: 0 })
  await says('as before', clips, TUNE)
  await meanwhile(await at(48, -1), await at(32, -1), async () => {
    await agent([{ command: 'section.rename', params: { id: part, name: 'Tale' } }])
    await page.waitForTimeout(200)
  }, { beside: -3 })
  await says('a section that gets another name is made shorter all the same', async () => (await inspect()).sections.filter((section) => section.id === part).map(({ name, start, duration }) => [name, (start + duration) / QUARTER]), [['Tale', 32]])
  await undo()
  await agent([{ command: 'section.rename', params: { id: part, name: 'Verse' } }])
  await meanwhile(
    await at(80, 3),
    await at(88, 3),
    async () => {
      await agent([{ command: 'clip.move', params: { ids: [tune], startBy: -16 * QUARTER } }])
      await says('an agent moves the clip that is made longer', clips, EARLIER)
    },
    { beside: -3, on: await at(90, 3) },
  )
  await says('it stays where the agent put it', clips, EARLIER)
  await agent([{ command: 'clip.move', params: { ids: [tune], startBy: 16 * QUARTER } }])
  await says('and is put back', clips, TUNE)

  await meanwhile(await at(60, 3), await at(44, 3), async () => {
    await agent([{ command: 'track.set', params: { id: bassTrack, volume: -7 } }])
    await page.waitForTimeout(200)
  })
  await says('a change of another track leaves a drag alone', clips, EARLIER)
  await undo()
  await says('one step to undo', clips, TUNE)

  const verseEnds = async () => (await inspect()).sections.filter((section) => section.id === part).map((section) => (section.start + section.duration) / QUARTER)
  await meanwhile(await at(48, -1), await at(40, -1), async () => {
    await agent([{ command: 'section.set', params: { id: part, start: 16 * QUARTER, duration: 16 * QUARTER } }])
    await page.waitForTimeout(200)
  }, { beside: -3, on: await at(39, -1) })
  await says('a section that an agent made shorter stays so', verseEnds, [32])

  // A fade that goes on in the next part of a split clip is no longer than the clip in a copy.
  await agent([{ command: 'clip.set', params: { id: tune, fadeIn: 24 * QUARTER } }])
  const [{ ids: parts }] = await agent([{ command: 'clip.split', params: { id: tune, time: 56 * QUARTER } }])
  await says('a clip in two parts', clips, ['Tune, from 13.1 to 15.1', 'Tune, from 15.1 to 21.1'])
  await shot('split-fade')
  await drag(await at(52, 3), await at(36, 3), { key: 'Alt' })
  await says('a copy of its first part', clips, ['Tune, from 9.1 to 11.1', 'Tune, from 13.1 to 15.1', 'Tune, from 15.1 to 21.1'])
  const copied = (await inspect()).tracks.find((track) => track.name === 'Lead').clips[0]
  step('fades in as long as it is', copied.fadeIn === 8 * QUARTER, String(copied.fadeIn / QUARTER))
  await undo()
  await agent([{ command: 'edit.delete', params: { ids: [parts[1]] } }, { command: 'clip.set', params: { id: tune, fadeIn: 0, duration: 32 * QUARTER } }])
  await says('in one again', clips, TUNE)

  await agent([{ command: 'clip.move', params: { ids: [tune], startBy: QUARTER / 2 } }])
  await says('a place inside a beat is said', clips, ['Tune, from 13.1 + 0.5 to 21.1 + 0.5'])

  await meanwhile(await at(60, 3), await at(44, 3), async () => {
    await agent([{ command: 'edit.delete', params: { ids: [tune] } }])
    await says('an agent deletes the clip that is moved', clips, [])
  })
  await says('nothing is asked of a clip that is gone', async () => [await clips(), await kit.locator('.kui-toast').count()], [[], 0])

  // More clips than one step to undo has commands: nothing is copied or muted, and the person is told.
  const [{ id: many }] = await agent([{ command: 'track.add', params: { name: 'Many', instrument: { kind: 'subtractive' } } }])
  const [{ id: small }] = await agent([{ command: 'clip.add', params: { track: many, pattern: tracks.find((track) => track.name === 'Lead').clips[0].pattern, start: 0, duration: QUARTER / 4 } }])
  for (let ids = [small]; ids.length < 1024; ) ids = [...ids, ...(await agent([{ command: 'edit.duplicate', params: { ids } }]))[0].ids]
  await chooseTrack('Many')
  await says('a thousand clips', async () => (await clips()).length, 1024)
  const first = await at(8.1, 5)
  await page.mouse.click(first.x, first.y)
  await page.keyboard.press('ControlOrMeta+a')
  const all = async () => (await inspect()).tracks.flatMap((track) => track.clips ?? [])
  const total = (await all()).length
  const refused = async (name, act) => {
    // One notice is shown at a time: with none in sight, the next is about this.
    const close = kit.locator('.kui-toast-close')
    while (await close.count()) await close.first().click()
    await act()
    const told = async () => (await kit.locator('.kui-toast').allInnerTexts()).some((text) => text.includes(`${total} clips`) && text.includes('1000'))
    await says(name, async () => [await told(), (await all()).filter((clip) => !clip.muted).length], [true, total])
  }
  await refused('too many to paste are told', async () => {
    await page.keyboard.press('ControlOrMeta+c')
    await page.keyboard.press('ControlOrMeta+v')
  })
  await refused('too many to mute', async () => {
    await page.mouse.click(first.x, first.y, { button: 'right' })
    await kit.getByTestId('music-clip-mute').click()
  })
  await refused('and too many to copy with a drag', async () => {
    // Far enough out to see where there is room for them all.
    for (let zoomed = 0; zoomed < 20 && (await at(700, 5)).x > 1200; zoomed += 1) {
      await page.keyboard.press('ControlOrMeta+-')
      await page.waitForTimeout(50)
    }
    await drag(await at(40, 2), await at(640, 2), { key: 'Alt' })
  })
})
