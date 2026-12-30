// The editor on its sample song, through the development host: node tests/open.mjs [chromium|webkit].
// It opens the song, shows its length, bars and tracks, draws it, offers the engine's menus, and
// passes Kition Base's shared editor test (`checkCommonEditor`) without a page error. With
// MUSIC_SHOTS set to a folder it saves a picture of the editor there. Run it with no HTTP proxy set: the dev
// server is on loopback.
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'
import { checkCommonEditor } from '@kition/base/dev-host/common-smoke'

const manifest = JSON.parse(readFileSync(new URL('../../kit.json', import.meta.url), 'utf8'))
const which = process.argv[2] === 'webkit' ? 'webkit' : 'chromium'
const server = await createServer({ configFile: new URL('../vite.config.ts', import.meta.url).pathname, server: { port: 0, host: '127.0.0.1' }, logLevel: 'error' })
await server.listen()
const origin = `http://127.0.0.1:${server.httpServer.address().port}`
const browser = await (which === 'webkit' ? webkit : chromium).launch()
let failures = 0
const step = (name, ok, detail = '') => {
  if (!ok) failures += 1
  console.log(`${ok ? 'PASS' : 'FAIL'} ${manifest.id} ${name}${detail ? ` - ${detail}` : ''}`)
}

/** How many colours a canvas shows, up to `most`. */
const colours = (canvas, most) =>
  canvas.evaluate((element, limit) => {
    const { width, height } = element
    const pixels = element.getContext('2d').getImageData(0, 0, width, height).data
    const seen = new Set()
    for (let at = 0; at < pixels.length && seen.size < limit; at += 4) seen.add((pixels[at] << 16) | (pixels[at + 1] << 8) | pixels[at + 2])
    return seen.size
  }, most)

try {
  const page = await (await browser.newContext({ viewport: { width: 1280, height: 720 }, deviceScaleFactor: process.env.MUSIC_SHOTS ? 2 : 1 })).newPage()
  const errors = []
  page.on('pageerror', (error) => errors.push(error.message))
  await page.goto(`${origin}/dev.html?locale=en-US`)
  const kit = await (await page.waitForSelector('#kit')).contentFrame()
  await kit.locator('.kui-app[data-ready]').first().waitFor({ state: 'attached', timeout: 60000 })

  const facts = (await kit.getByTestId('music-facts').innerText()).replace(/\s+/g, ' ').trim()
  step('facts', facts === '1:03 · 24 bars 5 tracks', facts)

  const canvas = kit.locator('[data-testid="music-canvas"] canvas').first()
  await canvas.waitFor({ state: 'visible', timeout: 30000 })
  let shown = 0
  for (let tries = 0; tries < 40 && shown < 6; tries += 1) {
    shown = await colours(canvas, 6)
    if (shown < 6) await page.waitForTimeout(100)
  }
  step('drawn', shown >= 6, `${shown} colours or more on the canvas`)

  const menus = await kit.locator('.kui-frame-top [data-kit-ui-id^="menu:"]').evaluateAll((items) => items.map((item) => item.getAttribute('data-kit-ui-id')))
  step('menus', menus.join(' ') === 'menu:File menu:Edit menu:View', menus.join(' '))
  if (process.env.MUSIC_SHOTS) await page.locator('#kit').screenshot({ path: join(process.env.MUSIC_SHOTS, `music-${which}.png`) })

  for (const result of await checkCommonEditor(kit, { exports: manifest.exports.length, zoom: true })) step(result.step, result.ok, result.detail)
  step('no page errors', errors.length === 0, errors.join(' | '))
} finally {
  await browser.close()
  await server.close()
}
console.log(`${which}: ${failures ? `${failures} failed` : 'all passed'}`)
process.exit(failures ? 1 : 0)
