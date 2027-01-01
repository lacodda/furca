// Updates an installed furca window to a newer one, for real, on Windows.
//
//   node tools/rehearse-update.mjs
//
// The one part of a program nothing else can check in time: an updater that is
// broken is found out by the release after it, on every machine that has it. So
// two furcas are built with a key made for the occasion, the older is installed,
// and somebody works in it: a repository open, a commit waiting for its hook, a
// message typed for the next one. It is offered an update that somebody else
// signed, then an old installer under a new number, and has to refuse both; then
// the real one.
//
// It installs furca over whatever furca the machine has, so it runs in CI and
// nowhere else.

import { execFileSync, spawn } from 'node:child_process'
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs'
import http from 'node:http'
import { tmpdir } from 'node:os'
import { basename, join } from 'node:path'
import { chromium } from 'playwright-core'

if (process.env.CI !== 'true' || process.platform !== 'win32') {
  console.error('This installs furca over the one the machine has: it is for a Windows runner in CI.')
  process.exit(2)
}

const OLDER = '0.0.1'
const NEWER = '0.0.2'
/** An early build beside them, on the alpha channel. */
const EARLY = '1.0.0-alpha.2'
const DEBUGGING_PORT = 9333
const PROGRAM = 'furca-desktop.exe'
const work = mkdtempSync(join(tmpdir(), 'furca-update-'))
const program = join(process.env.LOCALAPPDATA, 'Furca', PROGRAM)

const step = (words) => console.log(`\n== ${words}`)
const tauri = (...args) => execFileSync('pnpm', ['tauri', ...args], { stdio: 'inherit', shell: true })
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms))

function must(truth, words) {
  if (!truth) throw new Error(`not so: ${words}`)
  console.log(`   ${words}: yes`)
}

async function until(words, ask, seconds = 60) {
  const end = Date.now() + seconds * 1000
  let last
  while (Date.now() < end) {
    try {
      const answer = await ask()
      if (answer) {
        console.log(`   ${words}: yes`)
        return answer
      }
    } catch (error) {
      last = error
    }
    await sleep(250)
  }
  throw new Error(`not in ${seconds} s: ${words}${last ? ` (${last})` : ''}`)
}

// ------------------------------------------------------------- the builds --

function makeKey(name) {
  const file = join(work, name)
  tauri('signer', 'generate', '--ci', '--password', '""', '--write-keys', file)
  return { file, public: readFileSync(`${file}.pub`, 'utf8').trim() }
}

function build(version, key) {
  const config = join(work, `${version}.json`)
  writeFileSync(config, JSON.stringify({ version, plugins: { updater: { pubkey: key.public } } }))
  // Not optimised: what is rehearsed is the order of things, not their speed.
  tauri('build', '--debug', '--bundles', 'nsis', '--config', config)
  return join('target', 'debug', 'bundle', 'nsis', `Furca_${version}_x64-setup.exe`)
}

function sign(file, version, key) {
  tauri('signer', 'sign', '--private-key-path', key.file, '--password', '""', '--app-version', version, file)
  return readFileSync(`${file}.sig`, 'utf8').trim()
}

step('Build an older furca and a newer one')
const key = makeKey('key')
const stranger = makeKey('stranger')
const older = build(OLDER, key)
const newer = build(NEWER, key)
const strangersSignature = sign(newer, NEWER, stranger)
const signature = sign(newer, NEWER, key)

// ----------------------------------------------------------- the releases --

/** The release on offer: its version, and the signature of the newer setup. */
let offered = { version: NEWER, signature: strangersSignature }
const asked = []

/** What `furca release feed` writes of a release; crates/lacodda-update holds the
 * two halves to one shape. */
const feedOf = (version, signature, place) =>
  JSON.stringify({
    version,
    notes: `## [${version}] - 2027-01-14\n\n### Features\n\n- What is new\n\n## [${OLDER}]\n\n- What was\n`,
    platforms: { 'windows-x86_64': { signature, url: `${place}/download/v${version}/${basename(newer)}` } },
  })

const server = http.createServer((request, response) => {
  asked.push(request.url)
  const place = `http://127.0.0.1:${server.address().port}/releases`
  if (request.url === '/releases/latest/download/latest.json') {
    response.end(feedOf(offered.version, offered.signature, place))
  } else if (request.url === '/releases/latest/download/channels.json') {
    response.end(JSON.stringify({ format: 1, channels: { alpha: { version: EARLY } } }))
  } else if (request.url === `/releases/download/v${EARLY}/latest.json`) {
    response.end(feedOf(EARLY, signature, place))
  } else if (request.url.endsWith(basename(newer))) {
    const bytes = readFileSync(newer)
    response.writeHead(200, { 'content-length': bytes.length })
    response.end(bytes)
  } else {
    response.writeHead(404).end()
  }
})
await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve))

// ---------------------------------------------------------- the repository --

const ledger = join(work, 'ledger')
mkdirSync(ledger)
const git = (...args) => execFileSync('git', ['-C', ledger, ...args]).toString().trim()
git('init', '--quiet', '-b', 'main')
git('config', 'user.name', 'Ada Author')
git('config', 'user.email', 'ada@example.com')
// A runner's own hooks folder, should it have one, is not this repository's.
git('config', 'core.hooksPath', '.git/hooks')
writeFileSync(join(ledger, 'ledger.txt'), 'one\n')
git('add', '.')
git('commit', '--quiet', '-m', 'feat: begin')
writeFileSync(join(ledger, 'ledger.txt'), 'one\ntwo\n')
git('add', '.')
// A hook that says it has begun and takes as long as it is told to, as a slow
// check does.
const begun = join(work, 'begun').replaceAll('\\', '/')
const letGo = join(work, 'let-go').replaceAll('\\', '/')
writeFileSync(
  join(ledger, '.git', 'hooks', 'pre-commit'),
  `#!/bin/sh\n: > "${begun}"\nwhile [ ! -e "${letGo}" ]; do sleep 1; done\n`,
)

// ------------------------------------------------------------- the evening --

step('Install the older one')
execFileSync(older, ['/S'], { stdio: 'inherit' })
// The window is driven through the engine's own debugging port. By the registry,
// because the furca the installer starts takes no environment of ours. The
// machine's half and not the user's: a runner's programs are elevated, and the
// engine does not let the user's settings reach an elevated program.
execFileSync('reg', [
  'add', 'HKLM\\Software\\Policies\\Microsoft\\Edge\\WebView2\\AdditionalBrowserArguments',
  '/v', PROGRAM, '/t', 'REG_SZ', '/d', `--remote-debugging-port=${DEBUGGING_PORT}`, '/f',
])

const env = { ...process.env, FURCA_RELEASES: `http://127.0.0.1:${server.address().port}/releases` }
const first = spawn(program, [ledger], { env, stdio: 'ignore' })
const firstEnded = new Promise((resolve) => first.on('exit', resolve))

let browser
let page

async function connect() {
  browser = await until(
    'the window answers',
    () => chromium.connectOverCDP(`http://127.0.0.1:${DEBUGGING_PORT}`, { timeout: 2000 }),
    90,
  )
  page = await until('its page is there', () =>
    browser
      .contexts()
      .flatMap((context) => context.pages())
      .find((candidate) => candidate.url().includes('localhost')),
  )
  await page.locator('footer').waitFor()
}

const button = (name) => page.getByRole('button', { name, exact: true })
const mark = (version) => page.locator('footer').getByRole('button', { name: version })
const offer = (version) => page.getByRole('dialog', { name: `furca ${version}` })
const standing = () => page.getByRole('dialog', { name: 'Updates' })
const said = (version) => offer(version).getByRole('alert').textContent()
const description = () => page.getByLabel('What it does, in a line')

/** Opens what is known of updates, which asks again. */
async function lookAgain() {
  await page.keyboard.press('Control+k')
  await page.keyboard.type('Check for updates')
  await page.getByRole('option', { name: 'Check for updates' }).first().waitFor()
  await page.keyboard.press('Enter')
  await standing().waitFor()
}

/** What the programs of these names were started with, one to a line. */
function commandLines(names) {
  const filter = names.map((name) => `Name='${name}'`).join(' or ')
  const list = `Get-CimInstance Win32_Process -Filter "${filter}" | ForEach-Object CommandLine`
  return execFileSync('powershell', ['-NoProfile', '-Command', list]).toString()
}

const stop = () => execFileSync('taskkill', ['/F', '/IM', PROGRAM], { stdio: 'ignore' })

try {
  step('Work in it')
  await connect()
  await page.getByText('Local changes').first().click()
  await description().fill('count to two')
  await button('Commit 1 file').click()
  await until('git is at the commit', () => existsSync(begun))

  step('It hears of a newer one by itself')
  await mark(NEWER).waitFor({ timeout: 60_000 })
  await mark(NEWER).click()
  await offer(NEWER).getByText('What is new', { exact: true }).waitFor()
  must(!(await offer(NEWER).textContent()).includes('What was'), 'it says nothing this one has')

  step('It does not go while a commit is being made')
  await button('Update and restart').click()
  await until('it says what is going on', async () => (await said(NEWER)).includes('Committing in ledger'))
  must(!asked.some((url) => url.endsWith('.exe')), 'and brings nothing down meanwhile')
  writeFileSync(letGo, '')
  await until('the commit is made', () => git('log', '--format=%s', '-1') === 'feat: count to two')
  await page.keyboard.press('Escape')
  await description().fill('a message not sent yet')

  step('It is offered what somebody else signed')
  await mark(NEWER).click()
  await until('the button is there', () => button('Update and restart').isEnabled())
  await button('Update and restart').click()
  await until('it refuses', async () => (await said(NEWER)).includes('not signed by furca'))
  await page.keyboard.press('Escape')

  step('It is offered an old installer under a new number')
  offered = { version: '9.9.9', signature }
  await lookAgain()
  await button('What is new in 9.9.9').click()
  await until('the button is there', () => button('Update and restart').isEnabled())
  await button('Update and restart').click()
  await until('it refuses', async () => (await said('9.9.9')).includes('not signed by furca'))
  await page.keyboard.press('Escape')

  step('It looks at the alpha channel, and comes back')
  await lookAgain()
  await page.getByRole('radio', { name: 'Alpha' }).click()
  await button('Move to alpha').click()
  await until('the early build is offered', async () => (await standing().textContent()).includes(`Version ${EARLY} is out.`))
  offered = { version: NEWER, signature }
  await page.getByRole('radio', { name: 'Stable' }).click()
  await until('the finished one is offered again', async () => (await standing().textContent()).includes(`Version ${NEWER} is out.`))

  step('It is offered the newer one')
  await button(`What is new in ${NEWER}`).click()
  await until('the button is there', () => button('Update and restart').isEnabled())
  await button('Update and restart').click()
  must((await Promise.race([firstEnded, sleep(60_000).then(() => 'still open')])) === 0, 'the older one closed')

  step('The newer one comes up by itself')
  await browser.close().catch(() => {})
  await connect()
  await page.getByText('Local changes').first().click()
  await until('the repository is open, and the message typed is there', async () => (await description().inputValue()) === 'a message not sent yet')
  must((await mark(NEWER).count()) === 0, 'and nothing newer is offered')
  must(!commandLines([PROGRAM]).includes('ledger'), 'it was not started with what the older one was started with')
  await lookAgain()
  await until('it is the newer one', async () => (await standing().textContent()).includes(`furca ${NEWER}`))

  step('A copy unpacked apart does not replace the installed one')
  await browser.close().catch(() => {})
  stop()
  const apart = join(work, 'apart')
  mkdirSync(apart)
  copyFileSync(program, join(apart, PROGRAM))
  offered = { version: '0.0.3', signature }
  spawn(join(apart, PROGRAM), [ledger], { env: { ...env, FURCA_DESKTOP_DATA: join(work, 'data') }, stdio: 'ignore' })
  await connect()
  await mark('0.0.3').waitFor({ timeout: 60_000 })
  await mark('0.0.3').click()
  await offer('0.0.3').getByText('irm https://').waitFor()
  must((await button('Update and restart').count()) === 0, 'it shows the command, and no button to replace itself')
  step('Done')
} catch (error) {
  console.error(error)
  console.error(`asked of the releases: ${JSON.stringify(asked)}`)
  console.error(commandLines([PROGRAM, 'msedgewebview2.exe']))
  await page?.screenshot({ path: 'update-failed.png', timeout: 5000 }).catch(() => {})
  process.exitCode = 1
} finally {
  try {
    stop()
  } catch {
    // It is closed already.
  }
  server.close()
  process.exit()
}
