// What the editor's browser tests share: the editor on its sample song through the development
// host, a count of failures, and places in the arrangement. Run a test with no HTTP proxy set: the
// dev server is on loopback.
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'

const manifest = JSON.parse(readFileSync(new URL('../../kit.json', import.meta.url), 'utf8'))
/** As in `src/song/model.ts` and `src/arrange/frame.ts`. */
export const QUARTER = 10080
const HEAD = 46
const ROW = 52

/** A new song's file, as the engine makes it. */
export async function newSong() {
  const engine = new URL('../public/engine/', import.meta.url)
  const { default: init, MusicDocument } = await import(new URL('kition_music_kit.js', engine).href)
  await init({ module_or_path: readFileSync(new URL('kition_music_kit_bg.wasm', engine)) })
  return MusicDocument.create('Sample.kmusic', 0, 0).save()
}

/**
 * Runs `test` on the open editor in the browser the command line names, and ends the process with what
 * it found. `song` is a file to open in place of the sample.
 */
export async function withEditor(test, { locale = 'en-US', args = [], song } = {}) {
  const which = process.argv[2] === 'webkit' ? 'webkit' : 'chromium'
  const server = await createServer({ configFile: new URL('../vite.config.ts', import.meta.url).pathname, server: { port: 0, host: '127.0.0.1' }, logLevel: 'error' })
  await server.listen()
  const browser = await (which === 'webkit' ? webkit.launch() : chromium.launch({ args }))
  let failures = 0
  const step = (name, ok, detail = '') => {
    if (!ok) failures += 1
    console.log(`${ok ? 'PASS' : 'FAIL'} ${manifest.id} ${name}${detail ? ` - ${detail}` : ''}`)
  }
  const errors = []
  try {
    const page = await (await browser.newContext({ viewport: { width: 1280, height: 800 } })).newPage()
    page.setDefaultTimeout(10000)
    page.on('pageerror', (error) => errors.push(error.message))
    if (song) await page.route('**/sample/Sample.kmusic', (route) => route.fulfill({ body: Buffer.from(song), contentType: 'application/octet-stream' }))
    await page.addInitScript(() => {
      const { AudioContext } = window
      window.players = []
      window.AudioContext = class extends AudioContext {
        constructor(...given) {
          super(...given)
          window.players.push(this)
        }
      }
    })
    // Chromium on Linux once hung while it left a page whose player was at work: they are closed first, in two seconds at most.
    const closePlayers = () =>
      Promise.all(
        page.frames().map((frame) =>
          frame.evaluate(async () => {
            const open = (window.players ?? []).filter(({ state }) => state !== 'closed')
            if (open.length) await Promise.race([Promise.all(open.map((player) => player.close())), new Promise((done) => setTimeout(done, 2000))])
          }),
        ),
      )
    /** Opens the editor anew; `query` is more of the host's address, as `&role=viewer`. Answers its frame. */
    const open = async (query = '', language = locale) => {
      await closePlayers()
      await page.goto(`http://127.0.0.1:${server.httpServer.address().port}/dev.html?locale=${language}${query}`)
      const frame = await (await page.waitForSelector('#kit')).contentFrame()
      await frame.locator('.kui-app[data-ready]').first().waitFor({ state: 'attached', timeout: 60000 })
      await frame.waitForFunction(() => document.querySelector('[data-testid="music-canvas"] canvas')?.dataset.quarter, null, { timeout: 30000 })
      return frame
    }
    const kit = await open()
    const canvas = kit.locator('[data-testid="music-canvas"] canvas')

    /** The point of a beat (in quarter notes) and a row of the arrangement; row −1 is the sections, −2 the bars. */
    const at = async (quarters, row) => {
      const box = await canvas.boundingBox()
      const { from, top, quarter } = await canvas.evaluate((element) => ({ ...element.dataset }))
      const y = row === -2 ? 6 : row === -1 ? 35 : HEAD + row * ROW + 30 - Number(top)
      return { x: box.x + (quarters - Number(from) / QUARTER) * Number(quarter), y: box.y + y }
    }
    const drag = async (from, to, { key, beside = 0 } = {}) => {
      await page.mouse.move(from.x + beside, from.y)
      if (key) await page.keyboard.down(key)
      await page.mouse.down()
      await page.mouse.move((from.x + to.x) / 2 + beside, (from.y + to.y) / 2, { steps: 4 })
      await page.mouse.move(to.x + beside, to.y, { steps: 4 })
      await page.mouse.up()
      if (key) await page.keyboard.up(key)
    }
    const chooseTrack = (name) => kit.getByTestId('music-head').filter({ hasText: name }).first().click({ position: { x: 60, y: 14 } })
    /** The clips of the chosen track, as the editor says them. */
    const clips = () => kit.locator('.music-unseen button').allInnerTexts()
    /** Waits until `read` answers `wanted`; what it answered last. */
    const until = async (read, wanted) => {
      let answer
      for (let tries = 0; tries < 60; tries += 1) {
        answer = await read()
        if (JSON.stringify(answer) === JSON.stringify(wanted)) break
        await page.waitForTimeout(50)
      }
      return answer
    }
    const says = async (name, read, wanted) => {
      const answer = await until(read, wanted)
      const [said, right] = [JSON.stringify(answer), JSON.stringify(wanted)]
      step(name, said === right, said === right ? said : `${said}, not ${right}`)
    }
    /** Commands an agent runs in the open song. What each answered. */
    const agent = (steps) => page.evaluate(async (all) => (await window.devHost.connection().ai.run(all, false)).completed.map((one) => one.result), steps)
    /** The song as it is now. */
    const inspect = async () => (await page.evaluate(() => window.devHost.connection().ai.inspect())).details
    /**
     * Follows a track's level, picture by picture, from when nothing has been heard of it for a moment:
     * `quiet` is what it was then, `most` answers the highest since the last look, `now` the level now.
     */
    const meter = async (name, frame = kit) => {
      const bar = frame.getByTestId('music-head').filter({ hasText: name }).first().locator('.music-head-edge > span')
      const now = () => bar.evaluate((span) => Number(/scaleY\(([\d.]+)/.exec(span.style.transform)?.[1] ?? 0))
      let quiet = 1
      for (let [tries, still] = [0, 0]; tries < 100 && still < 3; tries += 1) {
        quiet = await now()
        still = quiet < 0.01 ? still + 1 : 0
        await page.waitForTimeout(50)
      }
      const follower = await bar.evaluateHandle((span) => {
        const held = { most: 0 }
        const look = () => {
          held.most = Math.max(held.most, Number(/scaleY\(([\d.]+)/.exec(span.style.transform)?.[1] ?? 0))
          if (span.isConnected) requestAnimationFrame(look)
        }
        look()
        return held
      })
      const most = () =>
        follower.evaluate((held) => {
          const { most: highest } = held
          held.most = 0
          return highest
        })
      return { quiet, most, now }
    }
    const shot = async (name) => {
      if (process.env.MUSIC_SHOTS) await page.locator('#kit').screenshot({ path: join(process.env.MUSIC_SHOTS, `music-${name}-${which}.png`) })
    }
    await test({ page, kit, open, canvas, at, drag, chooseTrack, clips, until, says, step, agent, inspect, meter, shot, which })
  } catch (error) {
    step('ran to its end', false, error.message)
  } finally {
    step('no page errors', errors.length === 0, errors.join(' | '))
    await browser.close()
    await server.close()
  }
  console.log(`${which}: ${failures ? `${failures} failed` : 'all passed'}`)
  process.exit(failures ? 1 : 0)
}
