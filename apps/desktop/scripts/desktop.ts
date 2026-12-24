// Build for the native host. CI runs the same command on each target OS.
import { copyFile, mkdir } from 'node:fs/promises'
import { join } from 'node:path'

const [mode, ...args] = process.argv.slice(2)
if (mode !== 'dev' && mode !== 'build') throw new Error('Pass dev or build')
if (args.some((arg) => arg.startsWith('--target') || arg === '-t')) {
  throw new Error('Build on the target OS so all three executables have the same architecture.')
}

async function run(cmd: string[]) {
  // Forward changes made by this process, including the local signing identity.
  const child = Bun.spawn(cmd, {
    env: process.env,
    stdin: 'inherit',
    stdout: 'inherit',
    stderr: 'inherit',
  })
  const code = await child.exited
  if (code !== 0) process.exit(code)
}
const release = mode === 'build' && !args.includes('--debug')
await run([
  'cargo',
  'build',
  '--locked',
  '-p',
  'clumsies',
  '-p',
  'clumsiesd',
  ...(release ? ['--release'] : []),
])
if (mode === 'build') {
  const { target_directory } = await Bun.$`cargo metadata --format-version 1 --no-deps`.json()
  const triple = (await Bun.$`rustc --print host-tuple`.text()).trim()
  const extension = process.platform === 'win32' ? '.exe' : ''
  const directory = 'src-tauri/binaries'
  await mkdir(directory, { recursive: true })
  for (const binary of ['clumsies', 'clumsiesd']) {
    const source = join(target_directory, release ? 'release' : 'debug', binary + extension)
    await copyFile(source, join(directory, binary + '-' + triple + extension))
  }
  if (process.platform === 'darwin' && !process.env.APPLE_SIGNING_IDENTITY) {
    process.env.APPLE_SIGNING_IDENTITY = '-'
  }
  args.push('--config', 'src-tauri/bundle.json')
}
await run(['bun', 'run', 'tauri', mode, ...args])
