import assert from 'node:assert/strict'
import test from 'node:test'
import { expectedNsisBinary, verifyInstalledBinary } from './verify-installed-binary.mjs'

test('accepts an installed binary with Tauri NSIS bundle-type patch applied', () => {
  const release = Buffer.from('MZ...prefix__TAURI_BUNDLE_TYPE_VAR_UNKsuffix...', 'ascii')
  const installed = Buffer.from('MZ...prefix__TAURI_BUNDLE_TYPE_VAR_NSSsuffix...', 'ascii')

  const result = verifyInstalledBinary(release, installed)
  assert.equal(result.mode, 'nsis-patched')
  assert.equal(result.sha256.length, 64)
})

test('accepts an exact match when binary patching was skipped or retained', () => {
  const unpatched = Buffer.from('MZ...prefix__TAURI_BUNDLE_TYPE_VAR_UNKsuffix...', 'ascii')
  assert.equal(verifyInstalledBinary(unpatched, Buffer.from(unpatched)).mode, 'exact')

  const alreadyPatched = Buffer.from('MZ...prefix__TAURI_BUNDLE_TYPE_VAR_NSSsuffix...', 'ascii')
  assert.equal(verifyInstalledBinary(alreadyPatched, Buffer.from(alreadyPatched)).mode, 'exact')
})

test('rejects an installed binary that differs outside the bundle-type marker', () => {
  const release = Buffer.from('MZ...prefix__TAURI_BUNDLE_TYPE_VAR_UNKsuffix...', 'ascii')
  const tampered = Buffer.from('MZ...prefix__TAURI_BUNDLE_TYPE_VAR_NSSsuffix..!', 'ascii')

  assert.throws(
    () => verifyInstalledBinary(release, tampered),
    /The installed executable differs from the release build/,
  )
})

test('rejects an installed binary with a different length', () => {
  const release = Buffer.from('MZ...prefix__TAURI_BUNDLE_TYPE_VAR_UNKsuffix...', 'ascii')
  const truncated = Buffer.from('MZ...prefix__TAURI_BUNDLE_TYPE_VAR_NSSsuffix..', 'ascii')

  assert.throws(
    () => verifyInstalledBinary(release, truncated),
    /The installed executable differs from the release build/,
  )
})

test('rejects ambiguous release binaries with duplicate bundle-type markers', () => {
  const duplicate = Buffer.from(
    '__TAURI_BUNDLE_TYPE_VAR_UNK__TAURI_BUNDLE_TYPE_VAR_UNK',
    'ascii',
  )

  assert.throws(
    () => expectedNsisBinary(duplicate),
    /Expected at most one Tauri bundle-type marker/,
  )
})
