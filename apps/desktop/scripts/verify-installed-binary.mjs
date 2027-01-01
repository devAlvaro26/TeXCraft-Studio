import { createHash } from 'node:crypto'
import { readFile } from 'node:fs/promises'
import { resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const UNPATCHED_BUNDLE_TYPE = Buffer.from('__TAURI_BUNDLE_TYPE_VAR_UNK', 'ascii')
const NSIS_BUNDLE_TYPE = Buffer.from('__TAURI_BUNDLE_TYPE_VAR_NSS', 'ascii')

// Tauri patches the single bundle-type marker from _UNK to _NSS while packaging
// the NSIS installer, then restores target/release/texcraft-desktop.exe afterward.
export function expectedNsisBinary(releaseBinary) {
  const offset = releaseBinary.indexOf(UNPATCHED_BUNDLE_TYPE)
  if (offset === -1) {
    return releaseBinary
  }
  if (releaseBinary.indexOf(UNPATCHED_BUNDLE_TYPE, offset + UNPATCHED_BUNDLE_TYPE.length) !== -1) {
    throw new Error('Expected at most one Tauri bundle-type marker in the release build.')
  }
  const patched = Buffer.from(releaseBinary)
  NSIS_BUNDLE_TYPE.copy(patched, offset)
  return patched
}

export function verifyInstalledBinary(releaseBinary, installedBinary) {
  const expectedNsis = expectedNsisBinary(releaseBinary)
  if (installedBinary.equals(expectedNsis)) {
    return {
      mode: expectedNsis === releaseBinary ? 'exact' : 'nsis-patched',
      sha256: sha256(installedBinary),
    }
  }
  if (installedBinary.equals(releaseBinary)) {
    return {
      mode: 'exact',
      sha256: sha256(installedBinary),
    }
  }
  throw new Error(
    `The installed executable differs from the release build (release=${releaseBinary.length} bytes sha256=${sha256(releaseBinary)}, expectedNsis=${expectedNsis.length} bytes sha256=${sha256(expectedNsis)}, installed=${installedBinary.length} bytes sha256=${sha256(installedBinary)}).`,
  )
}

function sha256(buffer) {
  return createHash('sha256').update(buffer).digest('hex')
}

function isExecutedDirectly() {
  if (!process.argv[1]) {
    return false
  }
  const entry = resolve(process.argv[1])
  const current = fileURLToPath(import.meta.url)
  return process.platform === 'win32'
    ? entry.toLowerCase() === current.toLowerCase()
    : entry === current
}

if (isExecutedDirectly()) {
  const [releasePath, installedPath] = process.argv.slice(2)
  if (!releasePath || !installedPath) {
    throw new Error('Usage: node verify-installed-binary.mjs <release-exe> <installed-exe>')
  }
  const [releaseBinary, installedBinary] = await Promise.all([
    readFile(releasePath),
    readFile(installedPath),
  ])
  const result = verifyInstalledBinary(releaseBinary, installedBinary)
  console.log(`Verified installed executable (${result.mode}, sha256=${result.sha256})`)
}
