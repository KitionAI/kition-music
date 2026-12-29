// Playing the sample song in the page: node tests/play.mjs [chromium|webkit].
// It is heard (the tracks' levels move), goes on at the pace of the clock, takes an edit while it
// plays, repeats a loop, and stops; keys of the keyboard play the chosen track until K is pressed again, also
// one that is held while the player is still being made, and every key that is let go of falls silent. What an audio thread
// still says of before a jump, or after another took its place, moves nothing. A song the player refuses is
// told with what to do. A level at a track's name falls as fast however many pictures are drawn.
import { withEditor, QUARTER } from './editor.mjs'

const seconds = (text) => {
  const [minutes, rest] = text.split(':')
  return Number(minutes) * 60 + Number(rest)
}

await withEditor(
  async ({ page, kit, open, at, drag, chooseTrack, says, step, until, agent, inspect, meter, shot }) => {
    const place = async () => seconds(await kit.getByTestId('music-place-seconds').innerText())
    const playing = (within = kit) => within.getByTestId('music-play').getAttribute('aria-label')
    /**
     * Reads until `passes`, for two seconds at most: a slow machine is later, and is not wrong for it.
     * What was read last, and after how many milliseconds.
     */
    const soon = async (read, passes, within = 2000) => {
      for (const from = Date.now(); ; await page.waitForTimeout(20)) {
        const now = await read()
        const after = Date.now() - from
        if (passes(now) || after >= within) return { now, after }
      }
    }
    /** A track's level now. */
    const level = (name) =>
      kit
        .getByTestId('music-head')
        .filter({ hasText: name })
        .first()
        .locator('.music-head-edge > span')
        .evaluate((bar) => Number(/scaleY\(([\d.]+)/.exec(bar.style.transform)?.[1] ?? 0))
    /**
     * The 800 ms in which one track is under 0.1, or those that begin two seconds after `pressed`: how long
     * after it they began, and the highest level in them of that track and of another.
     */
    const hush = (names, pressed) =>
      kit.evaluate(
        ([tracks, from]) =>
          new Promise((done) => {
            const heads = [...document.querySelectorAll('[data-testid="music-head"]')]
            const bars = tracks.map((name) => heads.find((head) => head.textContent.includes(name)).querySelector('.music-head-edge > span'))
            const held = { since: Date.now(), most: [0, 0] }
            const look = () => {
              const now = bars.map((bar) => Number(/scaleY\(([\d.]+)/.exec(bar.style.transform)?.[1] ?? 0))
              if (now[0] >= 0.1 && Date.now() - from < 2000) Object.assign(held, { since: Date.now(), most: [0, 0] })
              else held.most = held.most.map((most, at) => Math.max(most, now[at]))
              if (Date.now() - held.since < 800) requestAnimationFrame(look)
              else done({ after: held.since - from, most: held.most })
            }
            look()
          }),
        [names, pressed],
      )
    /** Waits until what the page knows now is in its picture. */
    const drawn = (within = kit) => within.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))))
    const failure = () => kit.locator('.music-failure').count()

    const ruler = await at(49, -2)
    await page.mouse.click(ruler.x, ruler.y)
    await says('go to the chorus', () => kit.getByTestId('music-place-bars').innerText(), '13.2')
    await page.keyboard.press('Space')
    const [drums, lead] = await Promise.all(['Drums', 'Lead'].map((name) => soon(() => level(name), (now) => now > 0.3)))
    step('the tracks are heard', drums.now > 0.3 && lead.now > 0.3, `drums ${drums.now} after ${drums.after} ms, lead ${lead.now} after ${lead.after} ms`)
    await shot('playing')

    const [from, clock] = [await place(), Date.now()]
    await page.waitForTimeout(3000)
    const [to, later] = [await place(), Date.now()]
    const slip = to - from - (later - clock) / 1000
    step('it keeps the pace of the clock', Math.abs(slip) < 0.25, `${(to - from).toFixed(2)} s played, ${slip.toFixed(3)} s off`)

    await kit.getByTestId('music-head').filter({ hasText: 'Lead' }).first().getByTestId('music-head-mute').click()
    const { after: silenced, most: [muted, others] } = await hush(['Lead', 'Drums'], Date.now())
    step('a mute is heard at once, and the song goes on', muted < 0.1 && others > 0.3 && (await place()) > to, `lead ${muted}, drums ${others}, from ${silenced} ms on`)

    await drag(await at(48, -2), await at(52, -2))
    const inside = await at(50, -2)
    await page.mouse.click(inside.x, inside.y)
    const [first, last] = [(48 * 60) / 92, (52 * 60) / 92]
    const inLoop = (now) => now >= first - 0.05 && now <= last + 0.05
    const { after: entered } = await soon(place, inLoop)
    const seen = []
    for (let look = 0; look < 40; look += 1) {
      seen.push(await place())
      await page.waitForTimeout(80)
    }
    const back = seen.slice(1).filter((now, index) => now < seen[index] - 1).length
    step('a loop repeats', back > 0 && seen.slice(-20).every(inLoop), `in it after ${entered} ms, back ${back} times, ${Math.min(...seen)} to ${Math.max(...seen)} s`)

    await page.keyboard.press('Space')
    const stopped = await soon(playing, (label) => label === 'Play (Space)')
    await drawn()
    const rest = await place()
    await page.waitForTimeout(400)
    step('it stops', stopped.now === 'Play (Space)' && Math.abs((await place()) - rest) < 0.02, `after ${stopped.after} ms, at ${rest} s, then ${await place()} s`)

    await chooseTrack('Keys')
    await page.waitForTimeout(1500)
    await page.keyboard.press('k')
    const keys = await meter('Keys')
    await page.keyboard.down('a')
    const played = await soon(keys.now, (now) => now > 0.2)
    await page.keyboard.up('a')
    step('a letter key plays the track', played.now > 0.2, `${played.now} after ${played.after} ms`)
    step('which was silent before', keys.quiet < 0.01, `${keys.quiet}`)
    const letters = () => kit.getByTestId('music-keyboard').getAttribute('aria-pressed')
    const were = await letters()
    await page.keyboard.press('k')
    const { now: are } = await soon(letters, (pressed) => pressed === 'false')
    step('K, which had the letter keys play, ends it', were === 'true' && are === 'false', `${were}, then ${are}`)

    // From behind the loop the song plays to its end, stops there, and starts anew.
    const ending = await at(78, -2)
    await page.mouse.click(ending.x, ending.y)
    await page.keyboard.press('Space')
    await says('it plays', playing, 'Pause (Space)')
    // From there it takes twelve seconds.
    const ended = await soon(playing, (label) => label === 'Play (Space)', 16_000)
    step('and stops at its end', ended.now === 'Play (Space)', `after ${ended.after} ms`)
    await kit.getByTestId('music-loop').click()
    await kit.getByTestId('music-play').click()
    const anew = await soon(place, (now) => now > 0.1 && now < 3)
    step('then it starts from the first bar', anew.now > 0.1 && anew.now < 3, `${anew.now} s after ${anew.after} ms`)
    await kit.getByTestId('music-play').click()
    await says('nothing failed', failure, 0)

    // Every key of the note editors is let go of: with its own finger, and when its editor goes away.
    await kit.getByTestId('music-head').filter({ hasText: 'Lead' }).first().getByTestId('music-head-mute').click()
    await chooseTrack('Lead')
    await kit.locator('[data-clip]').first().evaluate((clip) => clip.click())
    const silent = async (lead) => {
      await until(async () => (await lead.now()) < 0.01, true)
      return lead.now()
    }
    const press = async (testId, kind, finger) =>
      kit.getByTestId(testId).first().evaluate(
        (element, { type, pointerId }) => {
          // Fingers a test makes up cannot be captured.
          element.setPointerCapture = () => undefined
          const { left, top, height } = element.getBoundingClientRect()
          element.dispatchEvent(new PointerEvent(type, { pointerId, bubbles: true, cancelable: true, button: 0, clientX: left + 5, clientY: top + height / 2 }))
        },
        { type: kind, pointerId: finger },
      )
    const panel = (name) => kit.getByTestId(`music-panel-${name}`).click()
    await panel('steps')
    const name = await kit.locator('[data-testid^="music-steps-name-"]').first().getAttribute('data-testid')
    const sung = await meter('Lead')
    await press(name, 'pointerdown', 11)
    await press(name, 'pointerdown', 12)
    const named = await soon(sung.now, (now) => now > 0.2)
    step('a name of the steps is heard', sung.quiet < 0.01 && named.now > 0.2, `${named.now} after ${named.after} ms`)
    await press(name, 'pointerup', 11)
    await press(name, 'pointerup', 12)
    step('two fingers on it, both let go: it is silent', (await silent(sung)) < 0.01, `${await sung.now()}`)
    for (const [editor, key] of [['steps', name], ['notes', 'music-notes-keys']]) {
      await panel(editor)
      const held = await meter('Lead')
      await press(key, 'pointerdown', 13)
      const heard = await soon(held.now, (now) => now > 0.2)
      const clicked = Date.now()
      await panel('mixer')
      // A slow machine takes long to draw the mixer the first time, and no level falls until it has.
      await drawn()
      const [opened, rest] = [Date.now() - clicked, await soon(held.now, (now) => now < 0.01)]
      step(`a key held while the ${editor} go away falls silent`, heard.now > 0.2 && rest.now < 0.01, `${heard.now} after ${heard.after} ms, the mixer after ${opened} ms, ${rest.now} after ${rest.after} ms more, then ${await held.now()}`)
    }

    // The page hears late from the audio thread: what it is told of before a jump is not where the song is.
    await page.addInitScript(() => {
      const Node = window.AudioWorkletNode
      if (!Node) return
      window.late = 0
      window.AudioWorkletNode = class extends Node {
        constructor(...given) {
          super(...given)
          const { port } = this
          let hears = null
          port.addEventListener('message', (event) => (window.late ? setTimeout(() => hears?.(event), window.late) : hears?.(event)))
          port.start()
          Object.defineProperty(port, 'onmessage', { get: () => hears, set: (listener) => void (hears = listener) })
        }
      }
    })
    const [chorus, close] = [await at(49, -2), await at(94, -2)]
    const slow = await open()
    const placed = async () => seconds(await slow.getByTestId('music-place-seconds').innerText())
    const late = (by) => slow.evaluate((wait) => void (window.late = wait), by)
    /** The least and the most of the song's place in the next while. */
    const range = async (during) => {
      const seen = []
      for (const last = Date.now() + during; Date.now() < last; ) seen.push(await placed())
      return [Math.min(...seen), Math.max(...seen)]
    }
    await slow.getByTestId('music-play').click()
    await until(async () => (await placed()) > 0.3, true)
    await late(300)
    await page.waitForTimeout(400)
    await page.mouse.click(chorus.x, chorus.y)
    const there = (49 * 60) / 92
    await until(async () => (await placed()) > there - 0.3, true)
    const [least, most] = await range(700)
    step('a jump is not taken back by what was before it', least > there - 0.3 && most < there + 2, `${least} to ${most} s, asked for ${there.toFixed(2)}`)
    await agent([{ command: 'song.set', params: { sampleRate: 44100 } }])
    await until(() => playing(slow), 'Play (Space)')
    await drawn(slow)
    const [low, high] = await range(700)
    step('nor by an audio thread of another sample rate', high - low < 0.05 && low > there - 0.3 && high < there + 3, `${low} to ${high} s`)
    await late(0)

    // The song ends also while no picture is drawn, as in a window behind others.
    await slow.getByTestId('music-play').click()
    await page.mouse.click(close.x, close.y)
    await until(() => playing(slow), 'Pause (Space)')
    await until(async () => (await placed()) > (94 * 60) / 92 - 0.3, true)
    await slow.evaluate(() => void (window.requestAnimationFrame = () => 1))
    const over = await soon(() => playing(slow), (label) => label === 'Play (Space)', 8000)
    step('unseen, it stops at its end too', over.now === 'Play (Space)', `after ${over.after} ms`)

    // A key that is held while the player is still on its way is heard once it is there.
    const PLAYER = '**/engine/kition_music_player.wasm'
    /** Keeps the player back until what it answers is called. */
    const keepBack = async () => {
      let arrive = () => undefined
      const comes = new Promise((done) => void (arrive = done))
      await page.route(PLAYER, async (route) => {
        await comes
        await route.continue()
      })
      return arrive
    }
    const arrive = await keepBack()
    const early = await open()
    await early.getByTestId('music-head').filter({ hasText: 'Lead' }).first().click({ position: { x: 60, y: 14 } })
    await page.keyboard.press('k')
    const waited = await meter('Lead', early)
    await page.keyboard.down('a')
    arrive()
    await until(async () => (await waited.now()) > 0.2, true)
    step('a key held while the player is made is heard', waited.quiet < 0.01 && (await waited.now()) > 0.2, `${await waited.now()}`)
    await page.keyboard.up('a')
    step('until it is let go of', (await silent(waited)) < 0.01, `${await waited.now()}`)

    // With ten pictures a second, as on a busy machine, a level falls as fast: further from one to the next.
    const falls = await early.getByTestId('music-head').filter({ hasText: 'Lead' }).first().locator('.music-head-edge > span').evaluateHandle((bar) => {
      window.requestAnimationFrame = (draw) => setTimeout(() => draw(performance.now()), 100)
      const height = () => Number(/scaleY\(([\d.]+)/.exec(bar.style.transform)?.[1] ?? 0)
      const held = { most: 0, last: height() }
      new MutationObserver(() => {
        const now = height()
        Object.assign(held, { most: Math.max(held.most, held.last - now), last: now })
      }).observe(bar, { attributes: true, attributeFilter: ['style'] })
      return held
    })
    await page.keyboard.down('a')
    await soon(waited.now, (now) => now > 0.2)
    await page.keyboard.up('a')
    await silent(waited)
    const { most: fall } = await falls.jsonValue()
    step('a level falls by the time, not by the picture', fall > 0.1, `${fall.toFixed(3)} from one to the next`)
    await page.unroute(PLAYER)

    // Also in a song of so many notes that it is some blocks of sound before the player has it.
    const comeAtLast = await keepBack()
    const long = await open()
    const quick = Array.from({ length: 10 }, (_, note) => ({ start: 0, duration: 24, pitch: 60 + note, velocity: 0.1 }))
    await agent([
      { command: 'track.add', params: { name: 'Many', instrument: { kind: 'subtractive' } }, as: 'track' },
      { command: 'pattern.add', params: { name: 'Many', duration: QUARTER / 4, notes: quick }, as: 'pattern' },
      { command: 'clip.add', params: { track: '$track', pattern: '$pattern', start: 0, duration: 15_000 * (QUARTER / 4) } },
    ])
    await long.getByTestId('music-head').filter({ hasText: 'Many' }).first().click({ position: { x: 60, y: 14 } })
    await page.keyboard.press('k')
    const lone = await meter('Many', long)
    await page.keyboard.down('a')
    comeAtLast()
    await until(async () => (await lone.now()) > 0.2, true)
    step('also the first key in a song of 150,000 notes', lone.quiet < 0.01 && (await lone.now()) > 0.2, `${await lone.now()}`)
    await page.keyboard.up('a')
    step('which falls silent too', (await silent(lone)) < 0.01, `${await lone.now()}`)
    await page.unroute(PLAYER)

    // Without its player the editor says so, and the next press tries again.
    let asked = 0
    await page.route(PLAYER, (route) => {
      asked += 1
      return route.abort()
    })
    const again = await open()
    const failed = () => again.getByTestId('music-failure').count()
    await says('a player that is not there is told', failed, 1)
    const before = asked
    await again.getByTestId('music-play').click()
    await until(() => asked > before, true)
    await says('nothing pretends to play', async () => [await failed(), await playing(again)], [1, 'Play (Space)'])
    await page.unroute(PLAYER)
    await again.getByTestId('music-play').click()
    await says('once it is there, it plays', async () => [await failed(), await playing(again)], [0, 'Pause (Space)'])
    await until(async () => seconds(await again.getByTestId('music-place-seconds').innerText()) > 0.2, true)
    const on = seconds(await again.getByTestId('music-place-seconds').innerText())
    step('from the start', on > 0.2 && on < 4, `${on} s`)

    // The player has less room for effects than a song needs, which the engine did not see: the person is told why.
    await page.addInitScript(() => {
      if (!window.AudioWorklet) return
      const { addModule } = AudioWorklet.prototype
      // Here it refuses every plan that is longer than the first, in place of half a gigabyte of delays.
      const refuses = `{
        const { Instance } = WebAssembly
        let first = 0
        WebAssembly.Instance = function (...given) {
          const { exports } = new Instance(...given)
          return { exports: { ...exports, music_load: (bytes) => (bytes > (first ||= bytes) ? -2 : exports.music_load(bytes)) } }
        }
      }`
      AudioWorklet.prototype.addModule = async function (url) {
        return addModule.call(this, URL.createObjectURL(new Blob([refuses, await (await fetch(url)).text()], { type: 'text/javascript' })))
      }
    })
    for (const [language, told, play] of [
      ['en-US', 'No sound: the song needs more memory for its effects than the player has. Remove or shorten a delay or a reverb.', 'Play (Space)'],
      ['zh-CN', '没有声音：这首歌的效果需要的内存超过了播放器的上限，请移除或缩短一个延迟或混响。', '播放（空格）'],
    ]) {
      const small = await open('', language)
      const why = () => small.getByTestId('music-failure').allInnerTexts()
      await small.getByTestId('music-play').click()
      await until(async () => seconds(await small.getByTestId('music-place-seconds').innerText()) > 0.2, true)
      const { id } = (await inspect()).tracks.find((track) => track.name === 'Lead')
      const [{ id: effect }] = await agent([{ command: 'effect.apply', params: { id, effect: { kind: 'delay' } } }])
      await says(`a song with too much for the player is told in ${language}`, async () => [await why(), await playing(small)], [[told], play])
      await agent([{ command: 'edit.delete', params: { ids: [effect] } }])
      await says('and no more without it', why, [])
      if ((await playing(small)) === play) await small.getByTestId('music-play').click()
      const stood = seconds(await small.getByTestId('music-place-seconds').innerText())
      await until(async () => seconds(await small.getByTestId('music-place-seconds').innerText()) > stood, true)
      step('then it plays', seconds(await small.getByTestId('music-place-seconds').innerText()) > stood && (await playing(small)) !== play)
    }
  },
  { args: ['--autoplay-policy=no-user-gesture-required'] },
)
