// The export dialog on the sample song, through the development host:
// node tests/export.mjs [chromium|webkit].
// The page writes the same WAV files a headless process does (`conformance/expected/sound.json`, which
// `bindings/wasm/tests/sound.rs` checks too), stops an export that is asked to, and writes a file for
// each track. Run it with no HTTP proxy set: the dev server is on loopback.
import { readFileSync } from 'node:fs'
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'

const which = process.argv[2] === 'webkit' ? 'webkit' : 'chromium'
const expected = JSON.parse(readFileSync(new URL('../../conformance/expected/sound.json', import.meta.url), 'utf8'))['Sample.kmusic']
const server = await createServer({ configFile: new URL('../vite.config.ts', import.meta.url).pathname, server: { port: 0, host: '127.0.0.1' }, logLevel: 'error' })
await server.listen()
const origin = `http://127.0.0.1:${server.httpServer.address().port}`
const browser = await (which === 'webkit' ? webkit : chromium).launch()
let failures = 0
const step = (name, ok, detail = '') => {
  if (!ok) failures += 1
  console.log(`${ok ? 'PASS' : 'FAIL'} music ${name}${detail ? ` - ${detail}` : ''}`)
}

try {
  const page = await (await browser.newContext({ viewport: { width: 1280, height: 720 } })).newPage()
  const errors = []
  page.on('pageerror', (error) => errors.push(error.message))
  await page.goto(`${origin}/dev.html?locale=en-US`)
  const kit = await (await page.waitForSelector('#kit')).contentFrame()
  await kit.locator('.kui-app[data-ready]').first().waitFor({ state: 'attached', timeout: 60000 })

  const dialog = kit.getByTestId('music-export-dialog')
  const part = (name) => kit.getByTestId(`music-export-dialog-${name}`)
  const openDialog = async () => {
    const app = kit.locator('.kui-app').first()
    await app.focus()
    await app.press('ControlOrMeta+Shift+KeyE')
    await dialog.waitFor({ state: 'visible', timeout: 10000 })
  }
  /** Presses Export and answers the files the host got: their names, sizes and digests (FNV-1a, 32 bits). */
  const exported = async () => {
    const before = await page.evaluate(() => [...window.devHost.files.keys()])
    await part('export').click()
    await dialog.waitFor({ state: 'hidden', timeout: 90000 })
    return page.evaluate(
      (had) =>
        [...window.devHost.files.keys()].filter((path) => !had.includes(path)).map((path) => {
          const held = window.devHost.files.get(path).bytes
          const bytes = held instanceof Uint8Array ? held : new Uint8Array(held)
          let hash = 0x811c9dc5
          for (const byte of bytes) hash = Math.imul(hash ^ byte, 0x01000193)
          return { name: path.split('/').pop(), bytes: bytes.length, fnv1a: (hash >>> 0).toString(16).padStart(8, '0') }
        }),
      before,
    )
  }

  for (const depth of ['24', '16']) {
    await openDialog()
    if (depth === '16') await part('field-bitDepth').selectOption(depth)
    const files = await exported()
    const same = files.length === 1 && files[0].bytes === expected[depth].bytes && files[0].fnv1a === expected[depth].fnv1a
    step(`${depth} bit`, same && files[0].name.endsWith('.wav'), JSON.stringify(files))
  }

  await openDialog()
  const written = () => page.evaluate(() => window.devHost.files.size)
  const before = await written()
  await part('field-stems').click()
  await part('export').click()
  await part('stop').waitFor({ state: 'visible', timeout: 10000 })
  await part('stop').click()
  await part('stop').waitFor({ state: 'hidden', timeout: 10000 })
  step('stopped', (await dialog.isVisible()) && (await part('error').count()) === 0 && (await written()) === before)
  const stems = await exported()
  const apart = new Set(stems.map((file) => file.fnv1a)).size
  step('stems', stems.length === 5 && apart === 5 && stems.every((file) => file.bytes > 1e6), stems.map((file) => file.name).join(', '))
  step('no page errors', errors.length === 0, errors.join(' | '))
} finally {
  await browser.close()
  await server.close()
}
console.log(`${which}: ${failures ? `${failures} failed` : 'all passed'}`)
process.exit(failures ? 1 : 0)
