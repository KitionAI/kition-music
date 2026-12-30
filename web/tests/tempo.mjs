// The song's tempo by hand, on the sample song: node tests/tempo.mjs [chromium|webkit].
// The field shows and changes the tempo where the playhead is. On the ruler and in the menu beside the field
// a tempo change is added, changed and removed, and moves evenly to the next; each is one step to undo.
// The menu is gone through with the keys alone. An edit goes on from the one before, also from another control
// and before the engine has answered. What is entered for a change that an agent removed or changed meanwhile,
// or in a song that was opened anew, changes nothing, and the person is told.
import { QUARTER, withEditor } from './editor.mjs'

const redo = process.platform === 'darwin' ? 'Meta+Shift+z' : 'Control+Shift+z'

await withEditor(async ({ page, kit, open, at, until, says, step, agent, inspect, shot, which }) => {
  const field = kit.getByTestId('music-tempo')
  const box = field.locator('input')
  const place = kit.getByTestId('music-place-bars')
  const undo = () => page.keyboard.press('ControlOrMeta+z')
  /** The song's tempos: from which quarter note on, how fast, and whether it moves to the next. */
  const tempos = async () => (await inspect()).tempos.map(({ start, bpm, ramp }) => [start / QUARTER, bpm, ...(ramp ? ['moves'] : [])])
  const shown = async () => Number(await box.inputValue())
  const press = async (quarters, options = {}, beside = 0) => {
    const { x, y } = await at(quarters, -2)
    await page.mouse.click(x + beside, y + 6, options)
  }
  /** Leaves menus and fields: a key is the editor's again. */
  const leave = async () => {
    await page.keyboard.press('Escape')
    await says('the menu closes', () => kit.getByTestId('music-arrange-menu').or(kit.getByTestId('music-tempo-menu')).count(), 0)
  }
  /** The colour of the ruler a little after a place, where the mark of a tempo change is. */
  const colour = async (quarters) => {
    const canvas = kit.locator('[data-testid="music-canvas"] canvas')
    const [{ x, y }, { x: left, y: top }] = [await at(quarters, -2), await canvas.boundingBox()]
    return canvas.evaluate((element, [across, down]) => {
      const ratio = element.width / element.getBoundingClientRect().width
      return [...element.getContext('2d').getImageData(Math.round(across * ratio), Math.round(down * ratio), 1, 1).data].join()
    }, [x - left + 26, y - top + 3])
  }
  const ONE = [[0, 92]]
  /** On to the next control. WebKit goes to buttons with Option held, unless the computer is set otherwise. */
  const tab = () => page.keyboard.press(which === 'webkit' ? 'Alt+Tab' : 'Tab')
  const focused = (locator) => () => locator.evaluate((element) => element === document.activeElement)
  const told = () => kit.locator('.kui-toast').allInnerTexts().then((all) => all.some((text) => text.includes('was changed or removed')))

  await says('one tempo', async () => [await tempos(), await shown()], [ONE, 92])
  const [plain, eleven] = [await colour(32), await at(40, -2)]
  await press(32, { button: 'right' })
  await kit.getByTestId('music-tempo-add').click()
  await says('a change is added where the ruler was pressed, and nothing sounds another way', tempos, [[0, 92], [32, 92]])
  const entry = kit.getByTestId('music-tempo-bpm').locator('input')
  await says('its field is ready to be written in', () => entry.evaluate((input) => input === document.activeElement), true)
  await page.keyboard.press('ControlOrMeta+a')
  await page.keyboard.type('120')
  await page.keyboard.press('Enter')
  await says('it is faster from there on', tempos, [[0, 92], [32, 120]])
  await page.keyboard.press('ArrowUp')
  await says('an arrow key in it is one step', tempos, [[0, 92], [32, 121]])
  await says('and leaves the field no more than the next one', focused(entry), true)
  await page.keyboard.press('ArrowDown')
  await says('which goes back', tempos, [[0, 92], [32, 120]])
  await tab()
  await says('from it the Tab key goes to the rows', focused(kit.getByTestId('music-tempo-remove')), true)
  await page.keyboard.press('Shift+Tab')
  await says('and back', focused(entry), true)
  await leave()
  await undo()
  await undo()
  await says('it has a mark on the ruler', async () => (await colour(32)) !== plain, true)
  await shot('tempo')
  await undo()
  await says('one step to undo the speed', tempos, [[0, 92], [32, 92]])
  await undo()
  await says('and one the change', tempos, ONE)
  await says('its mark is gone', () => colour(32), plain)
  await page.keyboard.press(redo)
  await page.keyboard.press(redo)
  await says('and to redo', tempos, [[0, 92], [32, 120]])

  // A press on a mark, which is beside its place, goes to that place.
  await press(32, {}, 26)
  await says('the field shows the tempo at the playhead', async () => [await place.innerText(), await shown()], ['9.1', 120])
  await press(28)
  await says('and that before the change', async () => [await place.innerText(), await shown()], ['8.1', 92])
  await press(31)
  await page.keyboard.press('Space')
  await says('it follows while the song plays', shown, 120)
  await page.keyboard.press('Space')
  await box.fill('126.5')
  await page.keyboard.press('Enter')
  await says('and changes only that one', tempos, [[0, 92], [32, 126.5]])
  await page.keyboard.press('ArrowUp')
  await page.keyboard.press('ArrowUp')
  await page.keyboard.press('ArrowDown')
  await says('quick steps of it all count', tempos, [[0, 92], [32, 127.5]])

  // The same without the pointer: from the button beside the field.
  await kit.getByTestId('music-start').click()
  await box.click()
  await tab()
  await says('the button is after the field', focused(kit.getByTestId('music-tempo-changes')), true)
  await page.keyboard.press('Enter')
  const rows = kit.getByTestId('music-tempo-go')
  await says('all changes are in the menu', async () => (await rows.allInnerTexts()).map((text) => text.trim()), ['1.1: 92 BPM', '9.1: 127.5 BPM'])
  const [ramp, remove] = [kit.getByTestId('music-tempo-ramp'), kit.getByTestId('music-tempo-remove')]
  await says('the first cannot be removed', () => remove.isDisabled(), true)
  await says('the first row that can be pressed has the keys', focused(ramp), true)
  await page.keyboard.press('Enter')
  await says('the tempo moves evenly to the next', tempos, [[0, 92, 'moves'], [32, 127.5]])
  await says('the field says so', () => field.innerText().then((text) => text.includes('→ 127.5')), true)
  await page.keyboard.press('ArrowDown')
  await page.keyboard.press('ArrowDown')
  await says('the arrow keys go from row to row', focused(rows.nth(1)), true)
  await page.keyboard.press('Enter')
  await says('a row goes to its place', () => place.innerText(), '9.1')
  await says('the last has none to move to', () => ramp.isDisabled(), true)
  await shot('tempo-menu')
  await leave()

  const { duration } = await inspect()
  await press(16)
  await kit.getByTestId('music-tempo-changes').click()
  await kit.getByTestId('music-tempo-add').click()
  await says('a change on the way has the tempo of its place', tempos, [[0, 92, 'moves'], [16, 109.75, 'moves'], [32, 127.5]])
  step('and nothing sounds another way', (await inspect()).duration === duration, `${(await inspect()).duration}, ${duration}`)
  await rows.nth(2).click()
  await remove.click()
  await says('without the last, the one before it holds', tempos, [[0, 92, 'moves'], [16, 109.75]])
  await undo()
  await says('one step to undo', tempos, [[0, 92, 'moves'], [16, 109.75, 'moves'], [32, 127.5]])

  // An agent changes another tempo while the person writes: both are in the song.
  await press(16)
  await says('the field shows that change', shown, 109.75)
  await box.fill('100')
  await agent([{ command: 'song.setTempo', params: { tempos: [{ start: 0, bpm: 80 }, { start: 16 * QUARTER, bpm: 109.75 }, { start: 48 * QUARTER, bpm: 60 }] } }])
  await page.keyboard.press('Enter')
  await says('what an agent changed meanwhile stays', tempos, [[0, 80], [16, 100], [48, 60]])

  // One it changes or removes is not the one the person meant: neither it nor the one before gets the number.
  const sets = (...all) => agent([{ command: 'song.setTempo', params: { tempos: all.map(([start, bpm]) => ({ start: start * QUARTER, bpm })) } }])
  const dismiss = async () => {
    if (await told()) await kit.locator('.kui-toast-close').first().click()
    await says('it is read', told, false)
  }
  await box.fill('140')
  await sets([0, 80], [48, 60])
  await page.waitForTimeout(300)
  await page.keyboard.press('Enter')
  await says('a tempo entered for a change that is gone', async () => [await tempos(), await told()], [[[0, 80], [48, 60]], true])
  await says('the field shows the one that holds there', shown, 80)
  await dismiss()
  await sets([0, 80], [16, 100], [48, 60])
  await says('with a change there again', shown, 100)
  await box.fill('140')
  await sets([0, 80], [16, 110], [48, 60])
  await page.waitForTimeout(300)
  await page.keyboard.press('Enter')
  await says('or for one that has another tempo by now', async () => [await tempos(), await told(), await shown()], [[[0, 80], [16, 110], [48, 60]], true, 110])
  await dismiss()
  await press(16, { button: 'right' })
  await entry.fill('140')
  await sets([0, 80], [48, 60])
  await says('one that is gone from under the menu is told at once', told, true)
  await page.keyboard.press('Enter')
  await says('and nothing is changed', tempos, [[0, 80], [48, 60]])
  await leave()
  await dismiss()

  // The field and the ruler's menu, one after the other, while the engine has answered neither.
  await sets([0, 92])
  await says('one tempo again', shown, 92)
  await kit.evaluate(() => {
    const { postMessage } = Worker.prototype
    window.late = 500
    Worker.prototype.postMessage = function (...message) {
      if (window.late) setTimeout(() => postMessage.apply(this, message), window.late)
      else postMessage.apply(this, message)
    }
  })
  await box.fill('100')
  await page.keyboard.press('Enter')
  await press(32, { button: 'right' })
  await kit.getByTestId('music-tempo-add').click()
  await kit.evaluate(() => void (window.late = 0))
  await says('the second edit has what the first one made', tempos, [[0, 100], [32, 100]])
  await leave()

  // The song is opened anew from its file: what was entered was for the one before.
  const saved = () => until(() => page.evaluate(() => window.devHost.changes.at(-1)?.dirty === false), true)
  /** Another program writes the file, and the editor opens it again. */
  const changedElsewhere = async () => {
    await page.evaluate(() => {
      const { files } = window.devHost
      const { bytes, version } = files.get('Sample.kmusic')
      files.set('Sample.kmusic', { bytes, version: version + 1 })
    })
    await page.waitForTimeout(2500)
  }
  await saved()
  await press(0)
  await says('at the start', shown, 100)
  await box.fill('140')
  await changedElsewhere()
  await page.keyboard.press('Enter')
  await says('a tempo entered for a song that was closed', async () => [await tempos(), await told()], [[[0, 100], [32, 100]], true])
  // Nor does what was played go on in the next.
  const loops = () => kit.getByTestId('music-loop').getAttribute('aria-pressed')
  await saved()
  await press(0)
  await page.keyboard.press('l')
  await says('the song repeats', loops, 'true')
  await page.keyboard.press('Space')
  await says('and plays', async () => (await place.innerText()) !== '1.1', true)
  await changedElsewhere()
  await says('the song opened in its place is at its start and does not repeat', async () => [await place.innerText(), await loops()], ['1.1', 'false'])
  await page.waitForTimeout(500)
  await says('and does not play by itself', () => place.innerText(), '1.1')
  await sets([0, 80], [16, 110], [48, 60])

  // Further out than there is room for the words, the marks are there still.
  const wide = () => kit.locator('[data-testid="music-canvas"] canvas').evaluate((element) => Number(element.dataset.quarter))
  await press(16)
  for (let zoomed = 0; zoomed < 20 && (await wide()) > 2; zoomed += 1) {
    await page.keyboard.press('ControlOrMeta+-')
    await page.waitForTimeout(50)
  }
  step('the whole song is small', (await wide()) <= 2, `${await wide()} pixels a beat`)
  await press(0, {}, 17)
  await says('a mark without words is pressed as well', async () => [await place.innerText(), await shown()], ['1.1', 80])
  await shot('tempo-far')

  const viewer = await open('&role=viewer')
  await viewer.getByTestId('music-tempo-changes').click()
  const off = async (id) => viewer.getByTestId(id).isDisabled()
  await says('a viewer changes nothing', async () => [await viewer.getByTestId('music-tempo').locator('input').isDisabled(), await off('music-tempo-ramp'), await off('music-tempo-remove')], [true, true, true])

  const chinese = await open('', 'zh-CN')
  await page.evaluate(() => window.devHost.setScheme('dark'))
  await agent([{ command: 'song.setTempo', params: { tempos: [{ start: 0, bpm: 92, ramp: true }, { start: 32 * QUARTER, bpm: 120 }, { start: 64 * QUARTER, bpm: 72.5 }] } }])
  await page.mouse.click(eleven.x, eleven.y + 6, { button: 'right' })
  await says('in Chinese', () => chinese.getByTestId('music-tempo-add').innerText().then((text) => text.trim()), '在 11.1 添加速度变化')
  await page.waitForTimeout(300)
  await shot('tempo-dark')
})
