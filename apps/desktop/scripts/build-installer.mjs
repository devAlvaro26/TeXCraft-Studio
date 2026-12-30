import { createHash } from 'node:crypto'
import { copyFile, mkdir, readFile, writeFile } from 'node:fs/promises'
import { join, resolve } from 'node:path'
import { run } from '@tauri-apps/cli'
import config from '../src-tauri/tauri.conf.json' with { type: 'json' }

// Windows version fields are unsigned 16-bit integers. Other tags still get a release.
function installerVersion(tag) {
  const parts = tag.replace(/^v/, '').split('.')
  const valid = parts.length === 3 && parts.every(
    part => /^(0|[1-9]\d{0,4})$/.test(part) && Number(part) <= 65535,
  )
  return valid ? parts.join('.') : config.version
}

if (process.platform !== 'win32' || process.arch !== 'x64') {
  throw new Error('Building the installer requires Windows and x64 Node.js.')
}

const version = installerVersion(process.env.RELEASE_TAG ?? '')
const target = resolve(process.env.CARGO_TARGET_DIR ?? '../../target')
const bundle = join(target, 'release/bundle/nsis', `${config.productName}_${version}_x64-setup.exe`)
const assets = join(target, 'release-assets')
const name = `TeXCraft-Studio_${version}_x64-setup.exe`
const installer = join(assets, name)

console.log(`Building TeXCraft Studio ${version} for Windows x64`)
await run(['build', '--ci', '--config', JSON.stringify({ version }), '--', '--locked'])

await mkdir(assets, { recursive: true })
await copyFile(bundle, installer)
const checksum = createHash('sha256').update(await readFile(installer)).digest('hex')
await writeFile(`${installer}.sha256`, `${checksum} *${name}\n`)
console.log(`Installer and SHA-256 checksum saved in ${assets}`)
