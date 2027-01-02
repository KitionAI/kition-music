// The instruments that play recordings of a real one: node tests/instruments.mjs [chromium|webkit].
// The page fetches the recordings of those the song plays, and only those, and each is heard: from the
// song and from a key. While they cannot be fetched the person is told once, the rest of the song plays, and
// they are asked for again. What is played while they are on their way begins with its first note once they
// are there, and a WAV file waits for them.
import { withEditor, QUARTER } from './editor.mjs'

await withEditor(
  async ({ page, kit, open, step, until, agent, meter }) => {
    const asked = []
    let there = false
    await page.route('**/instruments/*', async (route) => {
      asked.push(new URL(route.request().url()).pathname.split('/').at(-1))
      if (there) await route.continue()
      else await route.abort()
    })
    const toasts = () => kit.locator('.kui-toast').allInnerTexts()
    const press = (key) => page.keyboard.press(key)
    /** A track of its own that plays one long note after another, and is the only one heard. */
    const add = async (kind, pitches) => {
      const notes = pitches.map((pitch, at) => ({ start: at * QUARTER, duration: QUARTER, pitch, velocity: 0.8 }))
      const [track] = await agent([
        { command: 'track.add', params: { name: `Own ${kind}`, instrument: { kind } }, as: 'track' },
        { command: 'pattern.add', params: { name: kind, duration: pitches.length * QUARTER, notes }, as: 'pattern' },
        { command: 'clip.add', params: { track: '$track', pattern: '$pattern', start: 0, duration: 32 * QUARTER } },
        { command: 'track.set', params: { id: '$track', solo: true } },
      ])
      return track.id
    }

    step('a song that needs none asks for none', asked.length === 0, asked.join())
    const piano = await add('piano', [57, 60, 64, 69])
    const lost = await until(async () => (await toasts()).filter((text) => text.includes('could not be loaded')).length, 1)
    step('recordings that cannot be fetched are told', lost === 1, (await toasts()).join(' | '))
    await agent([{ command: 'track.rename', params: { id: piano, name: 'Own grand' } }])
    await until(() => asked.length > 2, true)
    await page.waitForTimeout(300)
    step('once', (await toasts()).filter((text) => text.includes('could not be loaded')).length <= 1, (await toasts()).join(' | '))

    there = true
    asked.length = 0
    await agent([{ command: 'track.rename', params: { id: piano, name: 'Own piano' } }])
    const grand = await meter('Own piano')
    await kit.getByTestId('music-play').click()
    await until(async () => (await grand.most()) > 0.1, true)
    const played = await until(async () => (await grand.most()) > 0.1, true)
    step('the next change asks again, and it is heard', played, asked.sort().join())
    step('only the instrument of the song is fetched, once', asked.sort().join() === 'piano.json,piano.opus', asked.join())
    await kit.getByTestId('music-play').click()

    // The one that sings, at a key.
    await agent([{ command: 'track.set', params: { id: piano, solo: false } }])
    await add('fiddle', [69, 72, 74, 76])
    await kit.getByTestId('music-head').filter({ hasText: 'Own fiddle' }).first().click({ position: { x: 60, y: 14 } })
    await until(() => asked.includes('fiddle.opus'), true)
    const sung = await meter('Own fiddle')
    await press('k')
    await until(async () => {
      await page.keyboard.down('a')
      await page.waitForTimeout(150)
      const heard = (await sung.now()) > 0.05
      await page.keyboard.up('a')
      return heard
    }, true)
    await page.keyboard.down('a')
    const key = await until(async () => (await sung.now()) > 0.05, true)
    step('a key plays it', key, `${await sung.now()}`)
    await page.keyboard.up('a')
    await until(async () => (await sung.now()) < 0.01, true)
    step('and lets go of it', (await sung.now()) < 0.01, `${await sung.now()}`)
    await press('k')
    step('nothing failed', (await kit.locator('.music-failure').count()) === 0)

    /** From now on recordings are on their way until the answer is called. */
    const holdBack = async () => {
      let come = () => undefined
      const onTheWay = new Promise((resolve) => (come = resolve))
      await page.unroute('**/instruments/*')
      await page.route('**/instruments/*', async (route) => {
        await onTheWay
        await route.continue()
      })
      return come
    }

    // Play is pressed while the recordings are on their way: a piece whose only note is its first is heard.
    const early = await open()
    const arrive = await holdBack()
    await agent([
      { command: 'track.add', params: { name: 'One note', instrument: { kind: 'piano' } }, as: 'track' },
      { command: 'pattern.add', params: { name: 'One', duration: 32 * QUARTER, notes: [{ start: 0, duration: QUARTER, pitch: 60, velocity: 0.8 }] }, as: 'pattern' },
      { command: 'clip.add', params: { track: '$track', pattern: '$pattern', start: 0 } },
      { command: 'track.set', params: { id: '$track', solo: true } },
    ])
    const note = await meter('One note', early)
    const place = () => early.getByTestId('music-place-seconds').innerText()
    const start = await place()
    await early.getByTestId('music-play').click()
    await page.waitForTimeout(800)
    const waits = [await note.most(), await place()]
    step('playing waits for the recordings', waits[0] < 0.01 && waits[1] === start, waits.join())
    arrive()
    // As for the piano above: a slow machine takes longer than one wait to read its recordings.
    await until(async () => (await note.most()) > 0.1, true)
    step('and begins with the first note', await until(async () => (await note.most()) > 0.1, true), await place())
    await early.getByTestId('music-play').click()

    // A file is asked for while the recordings are on their way: it has them.
    const slow = await open()
    const come = await holdBack()
    await agent([
      { command: 'track.add', params: { name: 'Zither', instrument: { kind: 'zither' } } },
    ])
    const app = slow.locator('.kui-app').first()
    await app.focus()
    await app.press('ControlOrMeta+Shift+KeyE')
    const dialog = slow.getByTestId('music-export-dialog')
    await dialog.waitFor({ state: 'visible' })
    const files = () => page.evaluate(() => [...window.devHost.files.keys()].filter((path) => path.endsWith('.wav')).length)
    const before = await files()
    await slow.getByTestId('music-export-dialog-export').click()
    await page.waitForTimeout(500)
    step('a file waits for the recordings', (await dialog.isVisible()) && (await files()) === before && (await slow.getByTestId('music-export-dialog-error').count()) === 0)
    come()
    await dialog.waitFor({ state: 'hidden', timeout: 60000 })
    step('and is written with them', (await files()) === before + 1, `${await files()}`)
  },
  { args: ['--autoplay-policy=no-user-gesture-required'] },
)
