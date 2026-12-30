// The mixer, the sound and the automation panel, on the sample song: node tests/panels.mjs [chromium|webkit].
// Levels, pans, sends, outputs and tracks are changed in the mixer; an instrument, its parameters and
// effects in the sound panel, whose keys and drums are played; keys of an automation are added, dragged,
// typed and deleted. Every gesture is one change of the song and one step to undo. The song is played: the
// meters and an automated fader follow it. Of two quick changes the second counts, also when it takes the
// first one back, and from whichever control of the value it comes. A menu that is opened again says what
// is, also after an undo or a refusal. What is not in the song yet of one automation is not taken for that
// of another. At the end the editor is opened view only, and nothing changes.
import { withEditor } from './editor.mjs'

await withEditor(
  async ({ page, kit, open, at, drag, chooseTrack, until, says, step, agent, inspect, meter, shot }) => {
    const id = (name, within = kit) => within.getByTestId(name)
    const panel = (name) => id(`music-panel-${name}`).click()
    const value = async (control) => Number(await control.getAttribute('data-value'))
    /** How often the song was changed, as the development host tells it. */
    const changes = async () => Number(/revision (\d+)/.exec(await page.locator('#status').innerText())?.[1] ?? 0)
    // From beside the panels: in a field the browser would undo the typing.
    const undo = async () => {
      const before = await changes()
      await id('music-lower-toggle').focus()
      await page.keyboard.press(process.platform === 'darwin' ? 'Meta+z' : 'Control+z')
      await until(async () => (await changes()) - before, 1)
    }
    /** What a person does: `read` answers `wanted` (or passes it) after one change of the song. */
    const does = async (name, act, read, wanted) => {
      const before = await changes()
      const passes = typeof wanted === 'function'
      let last
      await act()
      const look = async () => [passes ? wanted((last = await read())) || last : await read(), (await changes()) - before]
      await says(name, look, [passes ? true : wanted, 1])
      return last
    }
    /** The same, undone after it: all is as it was. */
    const once = async (name, act, read, wanted) => {
      const before = await read()
      await does(name, act, read, wanted)
      await undo()
      await says(`undo: ${name}`, read, before)
    }
    const written = (control) => control.locator('input:not([type=range])')
    const type = async (control, text) => {
      await written(control).fill(text)
      await page.keyboard.press('Enter')
    }
    const pull = async (control, dx, dy) => {
      const box = await control.boundingBox()
      const from = { x: box.x + box.width / 2, y: box.y + box.height / 2 }
      await drag(from, { x: from.x + dx, y: from.y + dy })
    }
    const pick = async (opener, item) => {
      await opener.click()
      await id(item).click()
    }

    // The mixer.
    await panel('mixer')
    const strips = id('music-strip')
    const strip = (name) => strips.filter({ has: kit.locator('[data-testid="music-strip-name"]', { hasText: new RegExp(`^${name}$`) }) })
    const names = async () => (await id('music-strip-name').allInnerTexts()).join(' ')
    const bass = strip('Bass')
    const [fader, pan] = [id('music-strip-fader', bass), id('music-strip-pan', bass)]
    await says('the tracks as strips', names, 'Drums Bass Keys Lead Room Master')
    await says('the level of a track', () => value(fader), -4)
    await shot('mixer')
    await once('drag a fader up', () => pull(fader, 0, -20), () => value(fader), (db) => db > -4 && db <= 15)
    await once('double click a fader', () => fader.dblclick(), () => value(fader), 0)
    await once('a fader by its arrow key', () => fader.press('ArrowUp'), () => value(fader), -3.5)
    await once('type a level', () => type(id('music-strip-volume', bass), '-10'), () => value(fader), -10)
    await once('drag a pan', () => pull(pan, 14, 0), () => value(pan), (side) => side > 0 && side <= 1)

    // There and back before the engine has answered the first: here it answers late, or not at all until
    // it is told to refuse what was asked last.
    await kit.evaluate(() => {
      const { postMessage } = Worker.prototype
      window.late = 0
      window.holds = false
      window.refuse = null
      Worker.prototype.postMessage = function (...message) {
        const [asked] = message
        if (window.holds && asked.request?.method === 'execute') {
          window.holds = false
          window.refuse = () => this.dispatchEvent(new MessageEvent('message', { data: { id: asked.id, ok: false, error: 'invalid-params: no' } }))
        } else if (window.late) setTimeout(() => postMessage.apply(this, message), window.late)
        else postMessage.apply(this, message)
      }
    })
    const late = (by) => kit.evaluate((wait) => void (window.late = wait), by)
    const songs = async () => (await inspect()).tracks.find((track) => track.name === 'Bass')
    const thereAndBack = async (name, act, read, was) => {
      const before = await changes()
      await late(400)
      await act()
      await until(async () => (await changes()) - before, 2)
      await late(0)
      await page.waitForTimeout(500)
      await says(name, async () => [await read(), (await songs()).volume, await changes() - before], [was, -4, 2])
    }
    await thereAndBack('a fader up and down again', async () => {
      await fader.press('ArrowUp')
      await fader.press('ArrowDown')
    }, () => value(fader), -4)
    await thereAndBack('a level typed twice', async () => {
      await type(id('music-strip-volume', bass), '-10')
      await type(id('music-strip-volume', bass), '-4')
    }, () => value(fader), -4)
    const head = id('music-head').filter({ hasText: 'Bass' }).first()
    for (const [name, button, field] of [
      ['mute', id('music-strip-mute', bass), 'muted'],
      ['solo', id('music-strip-solo', bass), 'solo'],
      ['mute beside the clips', id('music-head-mute', head), 'muted'],
      ['solo beside the clips', id('music-head-solo', head), 'solo'],
    ]) {
      await thereAndBack(`${name} on and off again`, async () => {
        await button.click()
        await button.click()
      }, async () => [await button.getAttribute('aria-pressed'), (await songs())[field] === true], ['false', false])
    }
    // Two controls of one value: the second knows what the first has sent.
    for (const [name, one, other, field] of [
      ['muted beside the clips, heard again in the mixer', id('music-head-mute', head), id('music-strip-mute', bass), 'muted'],
      ['solo in the mixer, and no more beside the clips', id('music-strip-solo', bass), id('music-head-solo', head), 'solo'],
    ]) {
      await thereAndBack(name, async () => {
        await one.click()
        await other.click()
      }, async () => [await one.getAttribute('aria-pressed'), await other.getAttribute('aria-pressed'), (await songs())[field] === true], ['false', 'false', false])
    }
    // The same from menus, which are gone after each press.
    const twice = (opens, item) => async () => {
      for (let times = 0; times < 2; times += 1) {
        await opens()
        await id(item).click()
      }
    }
    const pointed = (point) => () => page.mouse.click(point.x, point.y, { button: 'right' })
    const keysSend = id('music-strip-send', strip('Keys'))
    await thereAndBack('a send before the fader and back', twice(() => id('music-strip-send-more', keysSend).click(), 'music-send-pre'), () => keysSend.getAttribute('data-pre'), null)
    await thereAndBack('a clip mute and heard', twice(pointed(await at(20, 1)), 'music-clip-mute'), async () => (await songs()).clips[0].muted === true, false)
    await thereAndBack('a section of one length and repeated', twice(pointed(await at(20, -1)), 'music-section-repeat'), async () => (await inspect()).sections.find((one) => one.name === 'Verse').fit, 'repeat')
    // Opened again at once, a menu says what is: also when what was pressed is undone, or refused, by then.
    const silent = async () => (await songs()).clips[0].muted === true
    const onClip = await at(20, 1)
    const row = id('music-clip-mute')
    const label = () => row.innerText().then((text) => text.trim())
    const opens = pointed(onClip)
    await opens()
    await row.click()
    await until(silent, true)
    await page.keyboard.press('ControlOrMeta+z')
    await until(silent, false)
    await opens()
    await says('after an undo the menu offers to mute', label, 'Mute Clip')
    await page.waitForTimeout(500)
    await says('and still does', label, 'Mute Clip')
    await row.click()
    await says('which it does', silent, true)
    await undo()
    await opens()
    await kit.evaluate(() => void (window.holds = true))
    await row.click()
    await opens()
    await says('while it is on its way, the menu says so', label, 'Unmute Clip')
    await kit.evaluate(() => window.refuse())
    await says('and no more once it is refused', label, 'Mute Clip')
    await page.waitForTimeout(500)
    await row.click()
    await says('so that a press mutes', silent, true)
    await undo()
    await panel('notes')
    const roll = id('music-notes-grid')
    await roll.focus()
    await page.keyboard.press('ControlOrMeta+a')
    await thereAndBack('notes mute and heard', twice(() => roll.click({ button: 'right', position: { x: 200, y: 60 } }), 'music-notes-menu-mute'), () => kit.locator('[data-note][data-muted="true"]').count(), 0)
    await panel('mixer')

    const leftOut = () => kit.locator('[data-testid="music-strip-mute"][data-left-out]').count()
    await once('solo leaves the others out', () => id('music-strip-solo', bass).click(), leftOut, 4)
    await once('mute a track', () => id('music-strip-mute', bass).click(), () => id('music-strip-mute', bass).getAttribute('aria-pressed'), 'true')

    const sends = () => id('music-strip-send', bass).count()
    await once('send to a submix', async () => { await id('music-strip-add-send', bass).click(); await id('music-add-send-to').first().click() }, sends, 1)
    const send = id('music-strip-send', strip('Keys'))
    await once('a send before the fader', () => pick(id('music-strip-send-more', send), 'music-send-pre'), () => send.getAttribute('data-pre'), 'true')
    const room = await strip('Room').getAttribute('data-track')
    await once('play into a submix', () => id('music-strip-output', bass).selectOption(room), () => id('music-strip-output', bass).inputValue(), room)

    const menu = (name, item) => pick(id('music-strip-more', strip(name)), `music-strip-menu-${item}`)
    await once('rename a track', async () => { await id('music-strip-name', bass).dblclick(); await id('music-strip-rename').fill('Low end'); await page.keyboard.press('Enter') }, names, 'Drums Low end Keys Lead Room Master')
    await once('move a track right', () => menu('Bass', 'right'), names, 'Drums Keys Bass Lead Room Master')
    await once('move a track left', () => menu('Lead', 'left'), names, 'Drums Bass Lead Keys Room Master')
    await once('duplicate a track', () => menu('Bass', 'duplicate'), async () => (await names()).split(' ').length, 8)
    await once('delete a submix that is sent to', () => menu('Room', 'delete'), async () => [await names(), await send.count()], ['Drums Bass Keys Lead Master', 0])
    await once('add a submix', () => pick(id('music-add-track', id('music-mixer-strips')), 'music-add-submix'), () => strips.count(), 7)

    // A clip chosen in the arrangement is not what Delete means in the panels.
    await chooseTrack('Drums')
    const clip = kit.locator('[data-clip]')
    await clip.first().evaluate((made) => made.click())
    await id('music-strip-mute', strip('Drums')).focus()
    await page.keyboard.press('Delete')
    await panel('sound')
    await id('music-add-effect', id('music-sound-effects')).focus()
    await page.keyboard.press('Delete')
    await says('Delete in a panel leaves the clips', () => clip.count(), 2)

    // The sound.
    const pads = kit.locator('[data-testid="music-sound-drums"] [data-pitch]')
    const down = () => kit.locator('[data-pitch][data-down]').allInnerTexts()
    /** Follows a track from when it is silent: a drum is over before one looks twice. */
    let followed = null
    let loudest = 0
    const follow = async (name) => {
      followed = await meter(name)
      loudest = 0
      step(`${name} is silent before`, followed.quiet < 0.01, `${followed.quiet}`)
    }
    const sounds = async () => (loudest = Math.max(loudest, await followed.most())) > 0.2
    await pads.first().focus()
    await page.keyboard.press('ArrowRight')
    const second = await pads.nth(1).innerText()
    await follow('Drums')
    await page.keyboard.down('Enter')
    await says('a drum by the keyboard', async () => [await down(), await sounds()], [[second], true])
    await page.keyboard.up('Enter')
    await says('and let go', down, [])
    await shot('sound-drums')

    await panel('mixer')
    await id('music-strip-sound', strip('Lead')).click()
    const instrument = id('music-sound-instrument')
    const cutoff = id('music-param-cutoff', instrument)
    await says('a parameter of the instrument', () => value(cutoff), 2600)
    const key = kit.locator('[data-testid="music-sound-keys"] [data-pitch]').first()
    const box = await key.boundingBox()
    await page.mouse.move(box.x + 6, box.y + box.height - 6)
    await follow('Lead')
    await page.mouse.down()
    await says('a key by the pointer', async () => [(await down()).length, await sounds()], [1, true])
    await page.mouse.up()
    await says('and up', down, [])
    await once('drag a parameter', () => pull(cutoff.locator('input[type=range]'), 25, 0), () => value(cutoff), (hz) => hz !== 2600)
    await once("back to the sound's own value", () => cutoff.locator('.music-param-name').dblclick(), () => value(cutoff), 4000)
    await once('another preset', () => id('music-sound-preset').selectOption('warmPad'), () => value(cutoff), 900)
    // What a preset sets otherwise than the sound itself can be put back to the sound's own.
    await does('a preset', () => id('music-sound-preset').selectOption('warmPad'), () => value(cutoff), 900)
    await once("the sound's own value over the preset's", () => type(cutoff, '4000'), () => value(cutoff), 4000)
    await undo()

    const effects = id('music-sound-effect')
    const kinds = () => effects.evaluateAll((all) => all.map((one) => one.dataset.kind).join(' '))
    const add = (kind) => pick(id('music-add-effect', id('music-sound-effects')), `music-add-${kind}`)
    await does('add an effect', () => add('compressor'), kinds, 'compressor')
    await does('and one after it', () => add('delay'), kinds, 'compressor delay')
    const delay = effects.nth(1)
    const threshold = id('music-param-threshold', effects.first())
    await once('a parameter of an effect', () => type(threshold, '-30'), () => value(threshold), -30)
    await once('turn an effect off', () => id('music-sound-effect-on', delay).click(), () => delay.getAttribute('data-off'), 'true')
    await thereAndBack('an effect off and on again', async () => {
      await id('music-sound-effect-on', delay).click()
      await id('music-sound-effect-on', delay).click()
    }, () => delay.getAttribute('data-off'), null)
    const kept = await delay.getAttribute('data-effect')
    await panel('mixer')
    const insert = kit.locator(`[data-testid="music-strip-insert"][data-effect="${kept}"]`)
    await thereAndBack('an effect off and on again in the mixer', async () => {
      await id('music-strip-insert-on', insert).click()
      await id('music-strip-insert-on', insert).click()
    }, () => insert.getAttribute('data-off'), null)
    for (let steps = 0; steps < 4; steps += 1) await undo()
    await panel('sound')
    await once('drag an effect before another', async () => {
      const [grip, first] = [await id('music-sound-effect-grip', delay).boundingBox(), await effects.first().boundingBox()]
      await drag({ x: grip.x + grip.width / 2, y: grip.y + grip.height / 2 }, { x: grip.x + 10, y: first.y + 4 })
    }, kinds, 'delay compressor')
    await shot('sound-effects')
    await undo()
    await undo()
    await says('undo both effects', kinds, '')

    // The automation.
    await panel('automation')
    const target = id('music-lane-target')
    await target.selectOption({ label: 'Volume' })
    const lane = await id('music-lane-svg').boundingBox()
    const points = id('music-lane-key')
    const keys = () => points.evaluateAll((all) => all.map((one) => ({ time: Number(one.dataset.time), value: Number(one.dataset.value) })))
    const values = async () => (await keys()).map((one) => one.value)
    const point = (across, up) => page.mouse.dblclick(lane.x + lane.width * across, lane.y + lane.height * up)
    const bar = () => written(id('music-lane-bar')).inputValue()
    await does('double click adds a point', () => point(0.55, 0.3), () => points.count(), 1)
    await does('and a second', () => point(0.85, 0.7), () => points.count(), 2)
    await does('type its bar', () => type(id('music-lane-bar'), '17'), bar, '17')
    await does('type its beat', () => type(id('music-lane-beat'), '1'), async () => (await keys())[1]?.time, 16 * 4 * 10080)
    await type(id('music-lane-bar'), '20000')
    const refused = async () => (await kit.locator('.kui-toast').allInnerTexts()).filter((text) => text.includes('at most')).length
    await says('a bar no song has is told, and moves nothing', async () => [await refused(), await bar(), (await keys())[1]?.time], [1, '17', 16 * 4 * 10080])
    await does('type its value', () => type(id('music-lane-value'), '-40'), async () => (await values())[1], -40)
    await points.first().click()
    await does('the first at bar 13', () => type(id('music-lane-bar'), '13'), bar, '13')
    await does('at its first beat', () => type(id('music-lane-beat'), '1'), async () => (await keys())[0].time, 12 * 4 * 10080)
    await does('at 0 dB', () => type(id('music-lane-value'), '0'), values, [0, -40])
    await once('drag a point', () => pull(points.nth(1), -30, -20), keys, ([, second]) => second.value > -40 && second.time < 16 * 4 * 10080)
    // What was chosen is let go of when an undo moves the points, so that nothing deletes another.
    const chosen = () => id('music-lane-key').evaluateAll((all) => all.map((one) => one.hasAttribute('data-chosen')))
    await once('a point between the two', () => point(0.6, 0.5), () => points.count(), 3)
    await says('none is chosen after it', chosen, [false, false])
    await points.first().click()
    await points.nth(1).click({ modifiers: ['Shift'] })
    await says('both are chosen', chosen, [true, true])
    await points.first().click({ modifiers: ['Shift'] })
    await says('the first no more', chosen, [false, true])
    await points.first().click()
    await once('hold a value', () => id('music-lane-easing').selectOption('hold'), () => id('music-lane-easing').inputValue(), 'hold')
    await points.nth(1).click()
    await once('Delete takes the point', () => page.keyboard.press('Delete'), values, [0])
    await points.nth(1).click({ button: 'right' })
    await once('its menu does too', () => id('music-lane-menu-delete').click(), values, [0])
    await says('and the clips are all there', () => clip.count(), 1)
    await shot('automation')

    // Another parameter is chosen while the engine has not answered to a change of the one before.
    const start = await at(4, -2)
    await page.mouse.click(start.x, start.y)
    const { id: played } = await songs()
    const curve = (param, times) => ({ command: 'automation.set', params: { id: played, param, keys: times.map(([time, amount]) => ({ time: time * 10080, value: amount })) } })
    const curves = async () => {
      const { automations = [] } = await songs()
      return ['pan', 'volume'].map((param) => (automations.find((one) => one.param === param)?.keys ?? []).map(({ time, value: amount }) => [time / 10080, amount]))
    }
    await agent([curve('pan', [[0, 0]]), curve('volume', [[0, -8], [8, -4]])])
    await chooseTrack('Bass')
    const choose = async (name) => target.selectOption(await target.locator('option').filter({ hasText: new RegExp(`^(● )?${name}$`) }).first().getAttribute('value'))
    await choose('Pan')
    await says('the pan of another track', values, [0])
    await points.first().click()
    await late(1500)
    await type(id('music-lane-value'), '50')
    await choose('Volume')
    const own = await values()
    await id('music-lane-add').click()
    const more = await values()
    await late(0)
    step('its volume has its own points at once', own.join() === '-8,-4' && more.join() === '-8,-6,-4', `${own.join()}, then ${more.join()}`)
    await says('each parameter keeps its own curve', curves, [[[0, 0.5]], [[0, -8], [4, -6], [8, -4]]])
    await undo()
    await undo()
    await agent([curve('pan', []), curve('volume', [])])
    await says('without them', curves, [[], []])
    await chooseTrack('Lead')
    await choose('Volume')
    await says('the points of the first are there', values, [0, -40])

    // The song is played from bar 13, where all tracks sound.
    const ruler = await id('music-lane-ruler').boundingBox()
    const first = await points.first().boundingBox()
    await page.mouse.click(first.x + first.width / 2 + 1, ruler.y + ruler.height / 2)
    await says('go to a bar', () => id('music-place-bars').innerText(), '13.1')
    await panel('mixer')
    const cap = () => id('music-strip-fader', strip('Lead')).locator('.music-fader-cap').evaluate((made) => Number.parseFloat(made.style.bottom))
    const level = (name) => id('music-strip-level-left', strip(name)).getAttribute('data-db').then(Number)
    const started = await cap()
    await id('music-play').click()
    await says('the meters show what is heard', async () => (await level('Drums')) > -30 && (await level('Bass')) > -30 && (await level('Master')) > -30, true)
    await says('the automated fader goes down', async () => (await cap()) < started - 5, true)
    await shot('mixer-playing')
    await id('music-strip-solo', bass).click()
    await says('solo: only that track is heard', async () => (await level('Drums')) <= -50 && (await level('Lead')) <= -50 && (await level('Bass')) > -35, true)
    await id('music-play').click()
    const quiet = async () => Math.max(...(await Promise.all(['Drums', 'Bass', 'Keys', 'Lead', 'Room', 'Master'].map(level))))
    await until(async () => (await quiet()) <= -50, true)
    await says('stopped, they fall', async () => (await quiet()) <= -50, true)
    step('no playback failure', (await kit.locator('.music-failure').count()) === 0)

    // View only.
    const viewer = await open('&role=viewer')
    await id('music-panel-mixer', viewer).click()
    const still = id('music-strip-fader', viewer).first()
    await says('view only: the levels are shown', () => value(still), -3)
    await pull(still, 0, -20)
    await still.dblclick()
    await still.press('ArrowUp')
    await id('music-panel-automation', viewer).click()
    const flat = await id('music-lane-svg', viewer).boundingBox()
    await page.mouse.dblclick(flat.x + 100, flat.y + 40)
    await id('music-panel-mixer', viewer).click()
    step('and nothing changes', (await value(still)) === -3 && (await changes()) === 0, `${await value(still)} dB, ${await changes()} changes`)
  },
  { args: ['--autoplay-policy=no-user-gesture-required'] },
)
