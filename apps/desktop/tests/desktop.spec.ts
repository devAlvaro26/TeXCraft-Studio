import type { Navigation, RecoveryDraft } from '../src/lib/desktop'
import { expect, test, type Page } from '@playwright/test'

interface Host {
  text: string
  files: { path: string, text: string }[]
  main: number | null
  conflictEntry?: number
  cancelPicker: boolean
  invalidFile: boolean
  conflict: boolean
  pauseWrite: boolean
  finishWrite?: () => void
  closeWindow?: () => void
  destroyed: boolean
  jobs: { main: unknown, engine: unknown, trust: unknown, revisions: unknown }[]
  finishBuild?: (status: string) => void
  unresolvedCitation?: string
  rejectedIndexEntries?: number
  holdPreview?: boolean
  releasePreview?: () => void
  invalidPreview?: boolean
  requests: Navigation[]
  missingMap?: boolean
  pauseNavigation?: boolean
  finishNavigation?: () => void
  exported?: number
  lateProgress?: () => void
  recovery: (RecoveryDraft & { recoveredText: string, entry?: number })[]
  savedDrafts: { id: number, revision: number, text: string }[]
  discardedRecovery: string[][]
  exportedRecovery: string[]
  recoveryFailure?: string
  closed?: number
}

declare global {
  interface Window { host: Host }
}

// Only replace the native boundary. Svelte, CodeMirror, and close events run together.
test.beforeEach(async ({ page }) => {
  await page.addInitScript(() => {
    const host: Host = window.host = {
      files: [
        { path: 'main.tex', text: '\\input{parts/data}\n' },
        { path: 'parts/data.tex', text: '\\section{Data}\nArea\n' + 'Long chapter\n'.repeat(160) },
        { path: 'parts/references.bib', text: 'Bibliography' },
      ],
      main: null,
      jobs: [], requests: [], recovery: [], savedDrafts: [], discardedRecovery: [], exportedRecovery: [],
      text: '\\section{Introduction}\nFirst line\n\\subsection{Area}\nA = πr²\n',
      cancelPicker: false, invalidFile: false, conflict: false, pauseWrite: false, destroyed: false,
    }
    // A real three-page PDF with identifiable revisions, no TeX installation required.
    function preview(revision: number) {
      const objects = [
        '<< /Type /Catalog /Pages 2 0 R >>',
        '<< /Type /Pages /Count 3 /Kids [4 0 R 6 0 R 8 0 R] >>',
        '<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>',
      ]
      for (let i = 1; i <= 3; i++) {
        const content = 'BT /F1 20 Tf 40 940 Td (Revision ' + revision + ' page ' + i + ') Tj ET\n'
        objects.push('<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 1000] /Resources << /Font << /F1 3 0 R >> >> /Contents ' + (objects.length + 2) + ' 0 R >>')
        objects.push('<< /Length ' + content.length + ' >>\nstream\n' + content + 'endstream')
      }
      let pdf = '%PDF-1.4\n'
      let xref = 'xref\n0 ' + (objects.length + 1) + '\n0000000000 65535 f \n'
      objects.forEach((value, i) => {
        xref += String(pdf.length).padStart(10, '0') + ' 00000 n \n'
        pdf += (i + 1) + ' 0 obj\n' + value + '\nendobj\n'
      })
      return new TextEncoder().encode(pdf + xref + 'trailer\n<< /Size ' + (objects.length + 1)
        + ' /Root 1 0 R >>\nstartxref\n' + pdf.length + '\n%%EOF\n').buffer
    }

    let id = 0
    let revision = 0
    let project: number | null = null
    let pdfId: number | null = null
    const entries = new Map<number, { entry: number, revision: number }>()
    Object.assign(window, {
      isTauri: true,
      __TAURI_INTERNALS__: {
        metadata: { currentWindow: { label: 'main' } },
        transformCallback: (callback: (event: unknown) => void) => () =>
          callback({ id: 1, event: 'tauri://close-requested', payload: null }),
        async invoke(command: string, args: Record<string, unknown>) {
          const target = entries.get(Number(args?.id))
          if (args?.projectId !== undefined && args.projectId !== project) throw new Error('Wrong project')
          switch (command) {
            case 'start_build': {
              if (args.workspace !== (project ?? id)) throw new Error('Wrong workspace')
              const { main, engine, trust, revisions } = args
              const buildId = host.jobs.push({ main, engine, trust, revisions })
              const progress = args.progress as { onmessage: (event: unknown) => void }
              progress.onmessage({ buildId, phase: 'compiling' })
              if (buildId === 1) host.lateProgress = () => progress.onmessage({ buildId, phase: 'checking' })
              const status = await new Promise<string>(resolve => { host.finishBuild = resolve })
              if (status === 'success') pdfId = buildId
              const message = status === 'setup' ? 'Install Perl and check PATH.' :
                status === 'success' ? 'PDF ready' : status === 'canceled' ? 'Build canceled' : 'Build failed'
              const diagnostics = status === 'failed' ? [
                { file: project ? './parts/data.tex' : 'chapter.tex', line: 2, message: 'Undefined control sequence.',
                  target: project ? { kind: 'project', entry: 1 } : { kind: 'standalone' } },
                { file: '../outside.tex', line: 1, message: '<em>Untrusted</em>', target: null },
              ] : []
              const unresolvedCitation = status === 'success' ? host.unresolvedCitation ?? null : null
              const rejectedIndexEntries = status === 'success' ? host.rejectedIndexEntries ?? 0 : 0
              return {
                status, engine, distribution: 'MiKTeX', incremental: buildId > 1, passes: buildId > 1 ? 1 : 2, durationMs: 250,
                message, pdfId, diagnostics, unresolvedCitation, rejectedIndexEntries, log: '<em>Untrusted log</em>',
              }
            }
            case 'navigate': {
              const request = args.request as Navigation
              if (args.workspace !== (project ?? id)) throw new Error('Wrong workspace')
              host.requests.push(request)
              if (host.pauseNavigation) await new Promise<void>(resolve => { host.finishNavigation = resolve })
              if (request.kind !== 'labels') {
                if (request.pdfId !== pdfId) throw new Error('Wrong PDF')
                if (host.missingMap) throw { code: 'synctex', message: 'SyncTeX map unavailable.' }
                if (request.kind === 'forward') return { kind: 'page', page: 2, x: 180, y: 450 }
              } else if (request.action === 'complete') {
                return { kind: 'labels', labels: ['sec:data', 'sec:area'] }
              }
              return { kind: 'source', target: { kind: 'project', entry: 1 }, line: 2,
                character: request.kind === 'labels' ? 2 : 0 }
            }
            case 'read_preview': {
              if (args.pdfId !== pdfId || !pdfId) throw new Error('Wrong PDF')
              const requested = pdfId
              if (host.holdPreview) await new Promise<void>(resolve => { host.releasePreview = resolve })
              return host.invalidPreview ? new ArrayBuffer(0) : preview(requested)
            }
            case 'cancel_build':
              if (args.buildId !== host.jobs.length) throw new Error('Wrong build ID')
              host.finishBuild!('canceled')
              return
            case 'export_pdf':
              host.exported = Number(args.pdfId)
              return true
            case 'plugin:event|listen':
              if (args.event === 'tauri://close-requested') host.closeWindow = args.handler as () => void
              return 1
            case 'plugin:window|destroy':
              host.destroyed = true
              return
            case 'app_version':
              return '1.2.3'
            case 'open_project':
              if (host.cancelPicker) return null
              project = ++id
              entries.clear()
              host.main = null
              pdfId = null
              return { id: project, name: 'Geometry α', files: host.files.map(({ path }) =>
                ({ path, mainEligible: path.endsWith('.tex') })) }
            case 'open_project_file': {
              const entry = Number(args.entry)
              const { path, text } = host.files[entry]
              entries.set(++id, { entry, revision: 0 })
              return { id, entry, revision: 0, name: path.split('/').at(-1), path, text, lineEnding: 'LF', hasBom: false }
            }
            case 'set_main_document':
              if (!target) throw new Error('Unknown file')
              if (host.main !== target.entry) pdfId = null
              host.main = target.entry
              return host.main
            case 'close_project':
              project = null
              entries.clear()
              return
            case 'open_document':
              if (host.cancelPicker) return null
              if (host.invalidFile) throw { code: 'format', message: 'Invalid UTF-8.' }
              break
            case 'open_example':
            case 'reload_document':
              break
            case 'save_recovery_draft':
              host.savedDrafts.push({
                id: Number(args.id),
                revision: Number(args.revision),
                text: String(args.text),
              })
              return
            case 'list_recovery_drafts':
              return host.recovery.map(({ recoveredText: _text, entry: _entry, ...summary }) => summary)
            case 'discard_recovery': {
              const ids = args.ids as string[]
              host.discardedRecovery.push(ids)
              host.recovery = host.recovery.filter(item => !ids.includes(item.id))
              return
            }
            case 'export_recovery_draft': {
              const draftId = String(args.id)
              host.exportedRecovery.push(draftId)
              host.recovery = host.recovery.filter(item => item.id !== draftId)
              return true
            }
            case 'restore_recovery': {
              if (host.recoveryFailure) throw new Error(host.recoveryFailure)
              const ids = args.ids as string[]
              const items = host.recovery.filter(item => ids.includes(item.id))
              if (items[0]?.projectKey) {
                project = ++id
                entries.clear()
                host.main = null
                pdfId = null
                const documents = items.map(item => {
                  const entry = item.entry ?? 0
                  const file = host.files[entry]
                  entries.set(++id, { entry, revision: 0 })
                  return {
                    document: {
                      id, entry, revision: 0, name: file.path.split('/').at(-1), path: file.path,
                      text: file.text, lineEnding: 'LF', hasBom: false,
                    },
                    recoveredText: item.recoveredText,
                    diskChanged: item.diskChanged,
                  }
                })
                return {
                  project: {
                    id: project, name: items[0].projectName,
                    files: host.files.map(({ path }) => ({ path, mainEligible: path.endsWith('.tex') })),
                  },
                  documents,
                }
              }
              project = null
              revision = 0
              const item = items[0]
              return {
                project: null,
                documents: [{
                  document: {
                    id: ++id, entry: null, revision: 0, name: item.name, path: item.path,
                    text: host.text, lineEnding: 'CRLF', hasBom: true,
                  },
                  recoveredText: item.recoveredText,
                  diskChanged: item.diskChanged,
                }],
              }
            }
            case 'close_document':
              host.closed = Number(args.id)
              entries.delete(Number(args.id))
              return
            case 'save_document':
              if (target) {
                if (target.revision !== args.revision) throw new Error('Stale save')
                if (host.conflictEntry === target.entry) throw { code: 'conflict', message: 'File changed on disk.' }
                if (host.pauseWrite) await new Promise<void>(resolve => { host.finishWrite = resolve })
                host.files[target.entry].text = String(args.text)
                return ++target.revision
              }
              if (id !== args.id || revision !== args.revision) throw new Error('Stale save')
              if (host.conflict) throw { code: 'conflict', message: 'File changed on disk.' }
              if (host.pauseWrite) await new Promise<void>(resolve => { host.finishWrite = resolve })
              host.text = String(args.text)
              return ++revision
            default:
              throw new Error('Unexpected command ' + command)
          }
          revision = 0
          const name = 'Chapter α ' + 'long title '.repeat(16) + '.tex'
          return { id: ++id, entry: null, revision, text: host.text, name, path: name, lineEnding: 'CRLF', hasBom: true }
        },
      },
    })
  })
  await page.goto('/')
})

const source = (page: Page) => page.getByRole('textbox', { name: 'LaTeX source' })
const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true })
const status = (page: Page) => page.locator('.save-state')

async function open(page: Page) {
  await expect(page.getByRole('button', { name: /Open file/ })).toBeEnabled()
  await page.keyboard.press('Control+o')
  await expect(source(page)).toBeFocused()
}

test('open, edit, undo to clean, redo, save, close, and reopen by keyboard', async ({ page }) => {
  await open(page)
  await expect(page.locator('footer')).toContainText('UTF-8 BOM')
  await page.keyboard.insertText('New content')
  await expect(status(page)).toHaveText('Unsaved changes')
  await page.keyboard.press('Control+z')
  await expect(status(page)).toHaveText('Saved')
  await page.keyboard.press('Control+y')
  await expect(status(page)).toHaveText('Unsaved changes')
  await page.keyboard.press('Control+s')
  await expect(status(page)).toHaveText('Saved')
  await page.keyboard.press('Control+w')
  await expect(source(page)).toHaveCount(0)
  await open(page)
  await expect(source(page)).toContainText('New content')
  await expect(button(page, 'Undo')).toBeDisabled()
})

test('cancel close or cancel a replacement picker without losing the buffer', async ({ page }) => {
  await open(page)
  await page.keyboard.insertText('Keep me')
  await page.keyboard.press('Control+w')
  const dialog = page.getByRole('dialog')
  await expect(dialog).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(dialog).toBeHidden()
  await page.evaluate(() => { window.host.cancelPicker = true })
  await page.keyboard.press('Control+o')
  await button(page, 'Discard').click()
  await expect(source(page)).toBeFocused()
  await expect(source(page)).toContainText('Keep me')
  await expect(status(page)).toHaveText('Unsaved changes')
  await page.evaluate(() => window.host.closeWindow!())
  await button(page, 'Cancel').click()
  await expect(dialog).toBeHidden()
  await page.evaluate(() => window.host.closeWindow!())
  await dialog.getByRole('button', { name: 'Save' }).click()
  await expect.poll(() => page.evaluate(() => window.host.destroyed)).toBe(true)
  expect(await page.evaluate(() => window.host.closed)).toBeDefined()
  expect(await page.evaluate(() => window.host.text)).toContain('Keep me')
})

test('a failed save stops closing and reload requires explicit confirmation', async ({ page }) => {
  await open(page)
  await page.keyboard.insertText('My version')
  await page.evaluate(() => {
    window.host.text = 'Another version'
    window.host.conflict = true
    window.host.closeWindow!()
  })
  await page.getByRole('dialog').getByRole('button', { name: 'Save' }).click()
  await expect(page.getByRole('alert')).toContainText('File changed')
  expect(await page.evaluate(() => window.host.destroyed)).toBe(false)
  await button(page, 'Reload from disk').click()
  await button(page, 'Cancel').click()
  await expect(source(page)).toContainText('My version')
  await button(page, 'Reload from disk').click()
  await button(page, 'Discard and reload').click()
  await expect(source(page)).toHaveText('Another version')
  await expect(status(page)).toHaveText('Saved')
})

test('a failed replacement keeps edits and history after choosing Discard', async ({ page }) => {
  await open(page)
  await page.keyboard.insertText('Local edit')
  await page.evaluate(() => { window.host.invalidFile = true })
  await button(page, 'Open file').click()
  await button(page, 'Discard').click()
  await expect(page.getByRole('alert')).toContainText('Invalid UTF-8.')
  await expect(source(page)).toBeFocused()
  await expect(source(page)).toContainText('Local edit')
  await button(page, 'Undo').click()
  await expect(status(page)).toHaveText('Saved')
  await button(page, 'Redo').click()
  await button(page, 'Save').click()
  await expect(status(page)).toHaveText('Saved')
  expect(await page.evaluate(() => window.host.text)).toContain('Local edit')
})

test('typing during a save keeps later changes dirty and guards a queued quit', async ({ page }) => {
  await open(page)
  await page.evaluate(() => { window.host.pauseWrite = true })
  await page.keyboard.insertText('First')
  await page.keyboard.press('Control+s')
  await expect(status(page)).toHaveText('Saving…')
  await page.keyboard.insertText('Second')
  await page.evaluate(() => {
    window.host.closeWindow!()
    window.host.finishWrite!()
  })
  await button(page, 'Cancel').click()
  await expect(status(page)).toHaveText('Unsaved changes')
  expect(await page.evaluate(() => window.host.text)).not.toContain('Second')
  await expect(source(page)).toContainText('FirstSecond')
  await expect.poll(() => page.evaluate(() => window.host.savedDrafts.at(-1)?.text)).toContain('FirstSecond')
})

test('outline, search, focus navigation, shortcuts, and theme', async ({ page }) => {
  await button(page, 'Open example').click()
  await expect(source(page)).toBeFocused()
  await page.keyboard.press('F6')
  await expect(page.getByRole('navigation').locator('button').first()).toBeFocused()
  await page.keyboard.press('F6')
  await expect(source(page)).toBeFocused()
  await page.keyboard.press('Tab')
  await expect(source(page)).not.toBeFocused()
  await page.getByRole('button', { name: /Area/ }).click()
  await expect(page.locator('footer')).toContainText('Ln 3, Col 1')
  await page.keyboard.press('Control+f')
  await expect(page.locator('.cm-search input').first()).toBeFocused()
  await page.keyboard.press('Escape')
  await page.keyboard.press('F1')
  await expect(page.getByRole('dialog')).toBeVisible()
  await page.keyboard.press('Escape')
  await button(page, 'Use dark theme').click()
  await expect(button(page, 'Use light theme')).toBeVisible()
  await button(page, 'Toggle outline').click()
  await expect(page.getByRole('navigation')).toBeHidden()
})

test.describe('compact layout', () => {
  test.use({ deviceScaleFactor: 1.25, viewport: { width: 1024, height: 720 } })
  test('long names and wide equations stay within their panels', async ({ page }) => {
    await open(page)
    await page.keyboard.insertText('x + '.repeat(200))
    await button(page, 'Wrap lines').click()
    for (const [width, height] of [[1024, 720], [512, 360]]) {
      await page.setViewportSize({ width, height })
      for (const selector of ['.window', '.toolbar', '.editor-tools', '.status']) {
        expect(await page.locator(selector).evaluate(el => el.scrollWidth <= el.clientWidth)).toBe(true)
      }
      await expect(button(page, 'Save')).toBeInViewport()
      await expect(page.getByLabel('LaTeX engine', { exact: true })).toBeInViewport()
      await expect(status(page)).toBeInViewport()
    }
  })
})

const mainFile = (page: Page) => page.getByLabel('Main document', { exact: true })
const tab = (page: Page, name: string) => page.getByRole('tab', { name: new RegExp(name) })

async function openProject(page: Page) {
  await expect(button(page, 'Open folder')).toBeEnabled()
  await page.keyboard.press('Control+Shift+o')
  await expect(mainFile(page)).toBeFocused()
  await expect(mainFile(page).locator('option')).toHaveCount(3)
  await mainFile(page).selectOption({ label: 'main.tex' })
  await expect(source(page)).toBeFocused()
  await expect(mainFile(page)).toHaveValue('0')
}

test('project tabs retain independent edits, selection, scroll, and history', async ({ page }) => {
  await openProject(page)
  await page.keyboard.insertText('Title')
  await button(page, 'data.tex').click()
  await expect(source(page)).toBeFocused()
  await page.keyboard.press('Control+End')
  await page.keyboard.insertText('Area formula')
  await page.keyboard.press('Shift+Home')
  const scroll = () => page.getByRole('tabpanel').locator('.cm-scroller').evaluate(el => el.scrollTop)
  await expect.poll(scroll).toBeGreaterThan(1000)
  const position = await scroll()
  await tab(page, 'main.tex').click()
  await expect(source(page)).toContainText('Title')
  await page.keyboard.press('Control+z')
  await expect(status(page)).toHaveText('Saved')
  await page.keyboard.press('Control+PageDown')
  await expect(tab(page, 'data.tex')).toHaveAttribute('aria-selected', 'true')
  await expect.poll(scroll).toBeCloseTo(position, 0)
  await expect.poll(() => page.evaluate(() => getSelection()?.toString())).toBe('Area formula')
  await page.keyboard.press('Control+z')
  await expect(status(page)).toHaveText('Saved')
  await page.keyboard.press('Control+y')
  await page.keyboard.press('Control+s')
  await expect(status(page)).toHaveText('Saved')
  expect(await page.evaluate(() => window.host.files[1].text)).toContain('Area formula')
  expect(await page.evaluate(() => window.host.main)).toBe(0)
  await button(page, 'data.tex').click()
  await expect(page.getByRole('tab')).toHaveCount(2)
  await tab(page, 'main.tex').click()
  await page.keyboard.press('Control+w')
  await expect(tab(page, 'main.tex')).toHaveCount(0)
  await expect(mainFile(page)).toHaveValue('0')
  await page.keyboard.press('Control+w')
  await expect(page.getByRole('tab')).toHaveCount(0)
  await page.getByRole('button', { name: /main.tex/ }).click()
  await expect(source(page)).toBeFocused()
})

test('cancel close, cancel replacement, then save all and close a project', async ({ page }) => {
  await openProject(page)
  await page.keyboard.insertText('Local title')
  await button(page, 'data.tex').click()
  await expect(source(page)).toBeFocused()
  await page.keyboard.insertText('Local chapter')
  await page.evaluate(() => window.host.closeWindow!())
  const dialog = page.getByRole('dialog')
  await expect(dialog).toContainText('main.tex and parts/data.tex')
  await button(page, 'Cancel').click()
  await expect(source(page)).toContainText('Local chapter')
  await tab(page, 'main.tex').click()
  await expect(source(page)).toContainText('Local title')
  await page.evaluate(() => { window.host.cancelPicker = true })
  await button(page, 'Open folder').click()
  await button(page, 'Discard all').click()
  await expect(source(page)).toBeFocused()
  await expect(page.getByRole('tab', { name: /Unsaved changes/ })).toHaveCount(2)
  await button(page, 'Close project').click()
  await button(page, 'Save all').click()
  await expect(button(page, 'Open example')).toBeVisible()
  expect(await page.evaluate(() => window.host.files.map(file => file.text))).toEqual([
    expect.stringContaining('Local title'), expect.stringContaining('Local chapter'), 'Bibliography',
  ])
})

test('a conflict in a background tab stops closing and identifies the unsaved file', async ({ page }) => {
  await openProject(page)
  await page.keyboard.insertText('Title')
  await button(page, 'data.tex').click()
  await expect(source(page)).toBeFocused()
  await page.keyboard.insertText('Unsaved text')
  await tab(page, 'main.tex').click()
  await page.evaluate(() => { window.host.conflictEntry = 1 })
  await button(page, 'Close project').click()
  await button(page, 'Save all').click()
  await expect(button(page, 'Reload from disk')).toBeVisible()
  await expect(source(page)).toContainText('Unsaved text')
  await expect(page.getByRole('tab', { name: /Unsaved changes/ })).toHaveCount(1)
  await expect(mainFile(page)).toHaveValue('0')
  await page.keyboard.press('Control+w')
  await button(page, 'Discard').click()
  await expect(source(page)).toContainText('Title')
  await expect(status(page)).toHaveText('Saved')
})

test('many tabs stay navigable by arrow keys and disambiguate duplicate names', async ({ page }) => {
  await page.evaluate(() => {
    for (let i = 0; i < 10; i++) window.host.files.push({ path: i + '/data.tex', text: 'Chapter ' + i })
  })
  await button(page, 'Open folder').click()
  await mainFile(page).selectOption('0')
  await expect(source(page)).toBeFocused()
  for (let i = 0; i < 10; i++) {
    await page.getByTitle(i + '/data.tex', { exact: true }).click()
    await expect(source(page)).toHaveText('Chapter ' + i)
  }
  await page.setViewportSize({ width: 512, height: 360 })
  const last = tab(page, '9/data.tex')
  await last.focus()
  await page.keyboard.press('Home')
  await expect(tab(page, 'main.tex')).toBeFocused()
  await page.keyboard.press('ArrowLeft')
  await expect(last).toBeFocused()
  await expect(last).toBeInViewport()
  await expect(source(page)).toHaveText('Chapter 9')
  await expect(button(page, 'Close project')).toBeInViewport()
  await expect(mainFile(page)).toHaveValue('0')
})

test('Save all captures every tab at the time of the request', async ({ page }) => {
  await openProject(page)
  await page.keyboard.insertText('Title')
  await button(page, 'data.tex').click()
  await expect(source(page)).toBeFocused()
  await page.keyboard.insertText('Initial')
  await mainFile(page).selectOption('1')
  await expect(mainFile(page)).toHaveValue('1')
  await expect(page.getByRole('tab')).toHaveCount(2)
  await page.evaluate(() => { window.host.pauseWrite = true })
  await page.keyboard.press('Control+Shift+s')
  await page.waitForFunction(() => !!window.host.finishWrite)
  await page.keyboard.insertText('Later')
  await page.evaluate(() => {
    window.host.pauseWrite = false
    window.host.finishWrite!()
  })
  await expect.poll(() => page.evaluate(() => window.host.files[1].text)).toContain('Initial')
  expect(await page.evaluate(() => window.host.files[1].text)).not.toContain('Later')
  await expect(source(page)).toContainText('InitialLater')
  await expect(status(page)).toHaveText('Unsaved changes')
})

const output = (page: Page) => page.getByRole('region', { name: 'Build output' })

test('compile requires trust, saves the project, and tracks edits during a build', async ({ page }) => {
  await openProject(page)
  await page.keyboard.insertText('Title')
  await button(page, 'data.tex').click()
  await expect(source(page)).toBeFocused()
  await page.keyboard.insertText('Chapter')
  await page.keyboard.press('Control+Enter')
  await button(page, 'Cancel').click()
  expect(await page.evaluate(() => window.host.jobs)).toHaveLength(0)
  await expect(status(page)).toHaveText('Unsaved changes')
  await page.keyboard.press('Control+Enter')
  await button(page, 'Trust and compile').click()
  await expect(output(page)).toContainText('Compiling main.tex')
  await expect(mainFile(page)).toBeDisabled()
  await expect(source(page)).toBeFocused()
  await expect(status(page)).toHaveText('Saved')
  expect(await page.evaluate(() => window.host.jobs)).toEqual([
    { main: 0, engine: 'pdflatex', revisions: [[2, 1], [3, 1]], trust: true },
  ])
  expect(await page.evaluate(() => window.host.files[1].text)).toMatch(/^Chapter\\section/)
  await page.keyboard.insertText('New edit')
  await page.evaluate(() => window.host.finishBuild!('success'))
  await expect(status(page)).toHaveText('Unsaved changes')
  await expect(output(page)).toContainText('Source changed')
  await button(page, 'Export previous PDF').click()
  expect(await page.evaluate(() => window.host.exported)).toBe(1)
  await button(page, 'Compile').click()
  await expect(output(page)).toContainText('Compiling')
  await page.evaluate(() => window.host.finishBuild!('failed'))
  await expect(button(page, 'Export previous PDF')).toBeVisible()
  await button(page, 'Build log').click()
  await expect(output(page).getByLabel('Build log output')).toHaveValue('<em>Untrusted log</em>')
  await expect(output(page).locator('em')).toHaveCount(0)
  await expect(source(page)).toContainText('New edit')
})

test('setup guidance, retry, cancel, and close discard no edits or stale jobs', async ({ page }) => {
  await openProject(page)
  await button(page, 'Compile').click()
  await button(page, 'Trust and compile').click()
  await expect(output(page)).toContainText('Compiling')
  await page.evaluate(() => window.host.finishBuild!('setup'))
  await expect(output(page)).toContainText('Install Perl')
  await button(page, 'Retry').click()
  await expect(output(page)).toContainText('Compiling')
  await page.evaluate(() => window.host.lateProgress!())
  await expect(output(page)).toContainText('Compiling')
  await page.keyboard.insertText('Edit')
  await button(page, 'Cancel build').click()
  await expect(output(page)).toContainText('Build canceled')
  await expect(source(page)).toContainText('Edit')
  await expect(status(page)).toHaveText('Unsaved changes')
  await button(page, 'Compile').click()
  await expect(output(page)).toContainText('Compiling')
  await button(page, 'Close project').click()
  await expect(button(page, 'Open example')).toBeVisible()
  await expect(output(page)).toHaveCount(0)
  await openProject(page)
  await button(page, 'Compile').click()
  await expect(button(page, 'Trust and compile')).toBeVisible()
})

test('an unresolved save conflict prevents tool execution', async ({ page }) => {
  await open(page)
  await page.keyboard.insertText('Local')
  await page.evaluate(() => { window.host.conflict = true })
  await button(page, 'Compile').click()
  await button(page, 'Trust and compile').click()
  await expect(button(page, 'Reload from disk')).toBeVisible()
  await expect(source(page)).toContainText('Local')
  expect(await page.evaluate(() => window.host.jobs)).toHaveLength(0)
})

async function compile(page: Page, result: 'success' | 'failed', trust = false) {
  await page.keyboard.press('Control+Enter')
  if (trust) await button(page, 'Trust and compile').click()
  await expect(output(page)).toContainText('Compiling')
  await page.evaluate(status => window.host.finishBuild!(status), result)
  await expect(output(page)).not.toContainText('Compiling')
}

const preview = (page: Page) => page.getByRole('region', { name: 'PDF preview' })

test('a citation warning keeps the current PDF available and clears after a bibliography edit', async ({ page }) => {
  await openProject(page)
  await button(page, 'references.bib').click()
  const library = page.getByRole('textbox', { name: 'BibTeX source' })
  await expect(library).toBeFocused()
  await page.evaluate(() => { window.host.unresolvedCitation = '<em>unknown</em>' })
  await compile(page, 'success', true)
  const summary = output(page).getByRole('status')
  const warning = 'PDF ready · Unresolved citation “<em>unknown</em>”'
  await expect(summary).toHaveText(warning)
  await expect(output(page).locator('.warning span:not(.sr-only)')).toHaveText(warning)
  await expect(output(page).locator('em')).toHaveCount(0)
  await expect(library).toBeFocused()
  await expect(preview(page)).toContainText('Revision 1 page 1')
  await button(page, 'Use dark theme').click()
  await page.setViewportSize({ width: 512, height: 360 })
  await expect(output(page).locator('.warning')).toBeInViewport()
  expect(await output(page).evaluate(el => el.scrollWidth <= el.clientWidth)).toBe(true)
  await expect(button(page, 'Export PDF')).toBeInViewport()
  await button(page, 'Export PDF').click()
  expect(await page.evaluate(() => window.host.exported)).toBe(1)
  await page.setViewportSize({ width: 1024, height: 720 })
  await library.focus()
  await page.keyboard.insertText('New entry')
  await expect(summary).toContainText('Source changed since build')
  await page.evaluate(() => { delete window.host.unresolvedCitation })
  await compile(page, 'success')
  await expect(summary).toHaveText('PDF ready')
  await expect(preview(page)).toContainText('Revision 2 page 1')
  await expect(library).toBeFocused()
})

test('index rejections keep the PDF current and can appear alongside a citation warning', async ({ page }) => {
  await openProject(page)
  await page.evaluate(() => { window.host.rejectedIndexEntries = 1 })
  await compile(page, 'success', true)
  const summary = output(page).getByRole('status')
  await expect(summary).toHaveText('PDF ready · MakeIndex rejected 1 entry')
  await expect(output(page).locator('.warning span:not(.sr-only)')).toHaveText('PDF ready · MakeIndex rejected 1 entry')
  await expect(preview(page)).toContainText('Revision 1 page 1')
  await expect(button(page, 'Export PDF')).toBeVisible()
  await expect(source(page)).toBeFocused()
  await page.evaluate(() => {
    window.host.rejectedIndexEntries = 2
    window.host.unresolvedCitation = 'unknown'
  })
  await page.setViewportSize({ width: 512, height: 360 })
  await compile(page, 'success')
  await expect(summary).toHaveText('PDF ready · Unresolved citation “unknown” · MakeIndex rejected 2 entries')
  await expect(button(page, 'Build log')).toBeInViewport()
  await page.evaluate(() => {
    delete window.host.unresolvedCitation
    delete window.host.rejectedIndexEntries
  })
  await compile(page, 'success')
  await expect(summary).toHaveText('PDF ready')
  await expect(output(page).locator('.warning')).toHaveCount(0)
})

test('the bibliography outline follows edits and opens an entry by keyboard', async ({ page }) => {
  await page.evaluate(() => {
    window.host.files[2] = {
      path: 'sources/Library.BIB',
      text: '@article{first, title={One}}\n@Comment{skip, example}\n@string{skip, note}\n@BOOK ( café:2, title={Two} )',
    }
  })
  await openProject(page)
  await button(page, 'Library.BIB').click()
  const keys = page.getByRole('navigation', { name: 'Citation keys' })
  await expect(keys.getByRole('button')).toHaveCount(2)
  await expect(page.locator('footer')).toContainText('BibTeX')
  await keys.getByRole('button', { name: /café:2/ }).press('Enter')
  await expect(page.getByRole('textbox', { name: 'BibTeX source' })).toBeFocused()
  await expect(page.locator('footer')).toContainText('Ln 4, Col 1')
  await page.keyboard.insertText('@misc{new, title={Three}}\n')
  await expect(keys.getByRole('button', { name: /new/ })).toBeVisible()
  await page.keyboard.press('Control+z')
  await expect(keys.getByRole('button')).toHaveCount(2)
  await tab(page, 'main.tex').click()
  await expect(page.getByRole('navigation', { name: 'Sections' })).toBeVisible()
})

test('preview keeps its page and zoom through a chapter error, repair, and cancellation', async ({ page }) => {
  await openProject(page)
  await compile(page, 'success', true)
  const pdf = preview(page)
  await expect(pdf).toContainText('Revision 1 page 1')
  await expect(pdf.locator('canvas').first()).toBeVisible()
  await expect(source(page)).toBeFocused()
  await page.keyboard.press('F6')
  await expect(pdf).toBeFocused()
  await page.keyboard.press('F6')
  await expect(mainFile(page)).toBeFocused()
  await page.keyboard.press('F6')
  await expect(source(page)).toBeFocused()
  await button(page, 'Zoom in').click()
  const zoom = await page.locator('.zoom').innerText()
  await button(page, 'Next page').click()
  await expect(page.getByLabel('Page number')).toHaveValue('2')
  await pdf.evaluate(el => { el.scrollTop += 80 })
  const position = await pdf.evaluate(el => el.scrollTop)
  await compile(page, 'failed')
  await expect(page.getByText('Previous PDF', { exact: true })).toBeVisible()
  await expect(pdf).toContainText('Revision 1 page 2')
  await expect(output(page)).toContainText('../outside.tex')
  await expect(output(page).getByRole('button', { name: /outside/ })).toHaveCount(0)
  await expect(output(page).locator('em')).toHaveCount(0)
  const jump = output(page).getByRole('button', { name: /parts\/data.tex · line 2/ })
  await jump.press('Enter')
  await expect(source(page)).toBeFocused()
  await expect(tab(page, 'data.tex')).toHaveAttribute('aria-selected', 'true')
  await expect(page.locator('footer')).toContainText('Ln 2, Col 1')
  await page.keyboard.insertText('New formula ')
  await tab(page, 'main.tex').click()
  await jump.click()
  await expect(source(page)).toContainText('New formula')
  await page.keyboard.press('Control+z')
  await expect(status(page)).toHaveText('Saved')
  await compile(page, 'success')
  await expect(pdf).toContainText('Revision 3 page 2')
  await expect(page.locator('.zoom')).toHaveText(zoom)
  await expect.poll(() => pdf.evaluate(el => el.scrollTop)).toBeCloseTo(position, 0)
  await expect(page.getByText('Previous PDF', { exact: true })).toHaveCount(0)
  await button(page, 'Compile').click()
  await expect(output(page)).toContainText('Compiling')
  await button(page, 'Cancel build').click()
  await expect(output(page)).toContainText('Build canceled')
  await expect(pdf).toContainText('Revision 3 page 2')
  await expect(page.getByText('Previous PDF', { exact: true })).toBeVisible()
  await mainFile(page).selectOption('1')
  await expect(pdf).toHaveCount(0)
  await expect(output(page)).toHaveCount(0)
})

test('split controls, compact PDF mode, and standalone diagnostic bounds', async ({ page }) => {
  await open(page)
  await compile(page, 'success', true)
  const pdf = preview(page)
  await expect(pdf).toContainText('Revision 1 page 1')
  const divider = page.getByRole('separator', { name: 'Source width' })
  await divider.press('ArrowLeft')
  await expect(divider).toHaveAttribute('aria-valuenow', '48')
  await divider.press('End')
  await expect(divider).toHaveAttribute('aria-valuenow', '60')
  await button(page, 'Zoom in').click()
  await button(page, 'Fit to width').click()
  await expect(button(page, 'Fit to width')).toHaveAttribute('aria-pressed', 'true')
  await page.setViewportSize({ width: 1024, height: 720 })
  await expect(page.getByRole('complementary')).toBeHidden()
  await page.setViewportSize({ width: 512, height: 360 })
  await expect(pdf).toBeHidden()
  await expect(button(page, 'Compile')).toBeInViewport()
  await button(page, 'PDF').click()
  await expect(source(page)).toBeHidden()
  await expect(pdf).toContainText('Revision 1 page 1')
  await page.getByLabel('Page number').fill('3')
  await page.getByLabel('Page number').press('Enter')
  await expect(pdf).toContainText('Revision 1 page 3')
  await button(page, 'Previous page').click()
  await expect(page.getByLabel('Page number')).toHaveValue('2')
  await compile(page, 'failed')
  const jump = output(page).getByRole('button', { name: /chapter.tex · line 2/ })
  await jump.click()
  await expect(source(page)).toBeFocused()
  await expect(page.locator('footer')).toContainText('Ln 2, Col 1')
  await page.keyboard.press('Control+a')
  await page.keyboard.insertText('Only one line')
  await jump.click()
  await expect(page.getByRole('alert')).toContainText('no longer in the document')
  await expect(source(page)).toHaveText('Only one line')
})

test('late PDF data cannot replace a newer build and an unreadable PDF can be retried', async ({ page }) => {
  await openProject(page)
  await page.evaluate(() => { window.host.holdPreview = true })
  await compile(page, 'success', true)
  await page.waitForFunction(() => !!window.host.releasePreview)
  await page.evaluate(() => { window.host.holdPreview = false })
  await compile(page, 'success')
  await expect(preview(page)).toContainText('Revision 2 page 1')
  await page.evaluate(() => { window.host.releasePreview!() })
  await page.evaluate(() => { window.host.invalidPreview = true })
  await compile(page, 'success')
  await expect(page.getByRole('alert')).toContainText('Could not load')
  await expect(preview(page)).toContainText('Revision 2 page 1')
  await page.evaluate(() => { window.host.invalidPreview = false })
  await button(page, 'Retry').click()
  await expect(preview(page)).toContainText('Revision 3 page 1')
  await button(page, 'Close project').click()
  await expect(preview(page)).toHaveCount(0)
})

test('page controls still reach every sheet at minimum zoom', async ({ page }) => {
  await openProject(page)
  await compile(page, 'success', true)
  const pdf = preview(page)
  await expect(pdf).toContainText('Revision 1 page 1')
  for (let i = 0; i < 5; i++) await button(page, 'Zoom out').click()
  await expect(page.locator('.zoom')).toHaveText('25%')
  const number = page.getByLabel('Page number')
  await expect(number).toHaveValue('1')
  await button(page, 'Next page').click()
  await expect(number).toHaveValue('2')
  await button(page, 'Next page').click()
  await expect(number).toHaveValue('3')
  await button(page, 'Editor').click()
  await button(page, 'Split').click()
  await expect(number).toHaveValue('3')
  await button(page, 'Previous page').click()
  await expect(number).toHaveValue('2')
})

test('SyncTeX maps page two through zoom and every rotation in both directions', async ({ page }) => {
  await openProject(page)
  await compile(page, 'success', true)
  const pdf = preview(page)
  await expect(pdf).toContainText('Revision 1 page 1')
  await button(page, 'Zoom in').click()
  const zoom = await page.locator('.zoom').innerText()
  const point = page.getByRole('img', { name: 'Source position' })
  for (const [index, [dx, dy]] of [[.30, .45], [.55, .30], [.70, .55], [.45, .70]].entries()) {
    if (index) await button(page, 'Rotate clockwise').click()
    await button(page, 'Show in PDF').click()
    await expect(pdf).toBeFocused()
    await expect(point).toBeInViewport()
    await expect(page.getByLabel('Page number')).toHaveValue('2')
    const bounds = (await page.getByRole('group', { name: 'Page 2', exact: true }).boundingBox())!
    const marker = (await point.boundingBox())!
    const x = marker.x + marker.width / 2
    const y = marker.y + marker.height / 2
    expect((x - bounds.x) / bounds.width).toBeCloseTo(dx, 2)
    expect((y - bounds.y) / bounds.height).toBeCloseTo(dy, 2)
    if (!index) await page.keyboard.press('Control+j')
    else {
      await page.keyboard.down('Control')
      await page.mouse.click(x, y)
      await page.keyboard.up('Control')
    }
    await expect(source(page)).toBeFocused()
    await expect(page.locator('footer')).toContainText('Ln 2, Col 1')
    const request = await page.evaluate(() => window.host.requests.at(-1))
    expect(request).toMatchObject({ kind: 'reverse', page: 2, pdfId: 1 })
    if (request?.kind === 'reverse') {
      expect(Math.abs(request.x - 180)).toBeLessThan(2)
      expect(Math.abs(request.y - 450)).toBeLessThan(2)
    }
    await expect(page.locator('.zoom')).toHaveText(zoom)
  }
  expect(await page.evaluate(() => window.host.requests[0])).toEqual({ kind: 'forward', pdfId: 1, documentId: 2, line: 1 })
})

test('missing maps and stale replies leave the PDF and editor usable', async ({ page }) => {
  await openProject(page)
  await compile(page, 'success', true)
  const pdf = preview(page)
  await expect(pdf).toContainText('Revision 1 page 1')
  await page.evaluate(() => { window.host.missingMap = true })
  await page.keyboard.press('Control+j')
  await expect(page.getByRole('alert')).toContainText('map unavailable')
  await expect(pdf).toContainText('Revision 1 page 1')
  await page.evaluate(() => { window.host.missingMap = false; window.host.pauseNavigation = true })
  await page.keyboard.press('Control+j')
  await page.waitForFunction(() => !!window.host.finishNavigation)
  await page.keyboard.insertText('New edit')
  await page.evaluate(() => window.host.finishNavigation!())
  await expect(button(page, 'Show in PDF')).toBeDisabled()
  await expect(page.getByLabel('Page number')).toHaveValue('1')
  await expect(source(page)).toBeFocused()
  await expect(source(page)).toContainText('New edit')
  await expect(page.getByRole('img', { name: 'Source position' })).toHaveCount(0)
})

test('TexLab needs trust, completes references, and jumps without saving the open buffers', async ({ page }) => {
  await openProject(page)
  await page.keyboard.insertText('📝 See \\ref{sec:d}')
  await page.keyboard.press('ArrowLeft')
  await page.keyboard.press('Control+Space')
  await expect(page.getByRole('dialog')).toContainText('trust')
  await page.keyboard.press('Escape')
  expect(await page.evaluate(() => window.host.requests)).toEqual([])
  await page.keyboard.press('Control+Space')
  await page.getByRole('button', { name: /Complete label/ }).click()
  await page.getByRole('option', { name: 'sec:data' }).click()
  await expect(source(page)).toContainText('📝 See \\ref{sec:data}')
  const query = await page.evaluate(() => window.host.requests[0])
  expect(query).toMatchObject({ kind: 'labels', action: 'complete', line: 1, character: 17, trust: true,
    buffers: [[2, expect.stringContaining('📝 See \\ref{sec:d}')]] })
  await page.keyboard.press('ArrowLeft')
  await page.keyboard.press('F12')
  await expect(tab(page, 'data.tex')).toHaveAttribute('aria-selected', 'true')
  await expect(page.locator('footer')).toContainText('Ln 2, Col 3')
  await tab(page, 'main.tex').click()
  await expect(status(page)).toHaveText('Unsaved changes')
  await page.keyboard.press('Control+z')
  await expect(source(page)).toContainText('📝 See \\ref{sec:d}')
  expect(await page.evaluate(() => window.host.jobs)).toHaveLength(0)
  expect(await page.evaluate(() => window.host.files[0].text)).not.toContain('sec:')
})

test('editing during a TexLab request discards late suggestions', async ({ page }) => {
  await openProject(page)
  await page.evaluate(() => { window.host.pauseNavigation = true })
  await page.keyboard.insertText('\\ref{sec:')
  await page.keyboard.press('Control+Space')
  await page.getByRole('button', { name: /Complete label/ }).click()
  await page.waitForFunction(() => !!window.host.finishNavigation)
  await page.keyboard.insertText('new}')
  await page.evaluate(() => window.host.finishNavigation!())
  await expect(source(page)).toContainText('\\ref{sec:new}')
  await expect(page.getByRole('listbox')).toHaveCount(0)
  await expect(status(page)).toHaveText('Unsaved changes')
})

test('SyncTeX reveals a hidden preview and restores the source on narrow screens', async ({ page }) => {
  await openProject(page)
  await compile(page, 'success', true)
  await expect(preview(page)).toContainText('Revision 1 page 1')
  await page.setViewportSize({ width: 512, height: 360 })
  await expect(preview(page)).toBeHidden()
  await button(page, 'Show in PDF').click()
  await expect(preview(page)).toBeFocused()
  await expect(page.getByRole('img', { name: 'Source position' })).toBeInViewport()
  await page.keyboard.press('Control+j')
  await expect(source(page)).toBeFocused()
  await expect(page.locator('footer')).toContainText('Ln 2, Col 1')
})

const engineSelect = (page: Page) => page.getByLabel('LaTeX engine', { exact: true })

test('engine selection defaults to pdfLaTeX, preserves trust, tracks changes, and resets per workspace', async ({ page }) => {
  await openProject(page)
  await expect(engineSelect(page)).toHaveValue('pdflatex')
  await engineSelect(page).selectOption('xelatex')
  await expect(engineSelect(page)).toHaveValue('xelatex')
  await page.keyboard.press('Control+Enter')
  await expect(page.getByRole('dialog')).toContainText('XeLaTeX')
  await button(page, 'Trust and compile').click()
  await expect(engineSelect(page)).toBeDisabled()
  await expect(output(page)).toContainText('Compiling main.tex with XeLaTeX')
  await page.evaluate(() => window.host.finishBuild!('success'))
  await expect(engineSelect(page)).toBeEnabled()
  await expect(output(page).getByRole('status')).toHaveText('PDF ready')
  await expect(preview(page)).toContainText('Revision 1 page 1')

  // Changing engine notes the change without discarding the paired PDF or trust.
  await engineSelect(page).selectOption('lualatex')
  await expect(output(page).getByRole('status')).toHaveText('PDF ready · Engine changed since build')
  await button(page, 'Show in PDF').click()
  await expect(preview(page)).toBeFocused()
  await engineSelect(page).selectOption('xelatex')
  await expect(output(page).getByRole('status')).toHaveText('PDF ready')

  // Switching to LuaLaTeX and failing keeps the previous XeLaTeX PDF readable without re-prompting for trust.
  await engineSelect(page).selectOption('lualatex')
  await compile(page, 'failed')
  await expect(page.getByText('Previous PDF', { exact: true })).toBeVisible()
  await expect(preview(page)).toContainText('Revision 1 page 1')
  await compile(page, 'success')
  await expect(preview(page)).toContainText('Revision 3 page 1')
  await expect(output(page).getByRole('status')).toHaveText('PDF ready')

  expect(await page.evaluate(() => window.host.jobs.map(job => ({ engine: job.engine, trust: job.trust })))).toEqual([
    { engine: 'xelatex', trust: true },
    { engine: 'lualatex', trust: false },
    { engine: 'lualatex', trust: false },
  ])

  // Closing the project and opening a standalone document resets the default to pdfLaTeX.
  await button(page, 'Close project').click()
  await open(page)
  await expect(engineSelect(page)).toHaveValue('pdflatex')
  await engineSelect(page).selectOption('lualatex')
  await compile(page, 'success', true)
  expect(await page.evaluate(() => window.host.jobs.at(-1))).toMatchObject({ main: null, engine: 'lualatex', trust: true })
})

test('unsaved edits queue a debounced recovery backup and about dialog shows legal notices', async ({ page }) => {
  await open(page)
  await page.keyboard.insertText('Unsaved draft ')
  await expect.poll(() => page.evaluate(() => window.host.savedDrafts.length), { timeout: 4000 }).toBe(1)
  expect(await page.evaluate(() => window.host.savedDrafts[0].text)).toContain('Unsaved draft ')

  await button(page, 'About TeXCraft Studio').click()
  const dialog = page.getByRole('dialog')
  await expect(dialog).toContainText('GNU General Public License, version 3 (GPL-3.0)')
  await expect(dialog).toContainText('WITHOUT ANY WARRANTY')
  await expect(dialog).toContainText('Version 1.2.3')
  await expect(dialog).toContainText('MPL-2.0')
  await page.keyboard.press('Escape')
  await expect(dialog).toBeHidden()
})

test('startup crash recovery restores project edits without overwriting disk, handles missing files, and supports discard', async ({ page }) => {
  await page.addInitScript(() => {
    window.host.recovery = [
      {
        id: 'a'.repeat(64),
        name: 'main.tex',
        path: 'main.tex',
        projectKey: 'p'.repeat(64),
        projectName: 'Geometry α',
        diskChanged: false,
        missing: false,
        savedAt: 1798830000,
        entry: 0,
        recoveredText: 'Recovered main content\n',
      },
      {
        id: 'b'.repeat(64),
        name: 'data.tex',
        path: 'parts/data.tex',
        projectKey: 'p'.repeat(64),
        projectName: 'Geometry α',
        diskChanged: true,
        missing: false,
        savedAt: 1798830001,
        entry: 1,
        recoveredText: 'Recovered chapter content\n',
      },
      {
        id: 'c'.repeat(64),
        name: 'deleted.tex',
        path: 'deleted.tex',
        projectKey: null,
        projectName: null,
        diskChanged: false,
        missing: true,
        savedAt: 1798829999,
        recoveredText: 'Lost file text\n',
      },
      {
        id: 'd'.repeat(64),
        name: 'discard-me.tex',
        path: 'discard-me.tex',
        projectKey: null,
        projectName: null,
        diskChanged: false,
        missing: false,
        savedAt: 1798829998,
        recoveredText: 'Old scratch\n',
      },
    ]
  })
  await page.goto('/')
  const dialog = page.getByRole('dialog')
  await expect(dialog).toContainText('Recover unsaved changes')
  await expect(dialog).toContainText('Geometry α')
  await expect(dialog).toContainText('Changed on disk since backup')
  await expect(dialog).toContainText('Original file missing')

  // Dismissing keeps the recovery banner available on the welcome screen.
  await page.keyboard.press('Escape')
  await expect(dialog).toBeHidden()
  await page.getByRole('button', { name: /Recover unsaved changes \(4\)/ }).click()
  await expect(dialog).toBeVisible()

  // Discard a standalone draft without modifying any document.
  await dialog.locator('.recovery-group', { hasText: 'discard-me.tex' }).getByRole('button', { name: 'Discard' }).click()
  expect(await page.evaluate(() => window.host.discardedRecovery)).toEqual([['d'.repeat(64)]])
  await expect(dialog).not.toContainText('discard-me.tex')

  // Save a copy of the missing-original draft and verify it clears from the list.
  await button(page, 'Save copy').click()
  expect(await page.evaluate(() => window.host.exportedRecovery)).toEqual(['c'.repeat(64)])
  await expect(dialog).not.toContainText('deleted.tex')

  // Keep the failure visible inside the modal and offer an export for each draft.
  await page.evaluate(() => { window.host.recoveryFailure = 'The original folder has moved.' })
  await button(page, 'Restore').click()
  await expect(dialog.getByRole('alert')).toContainText('original folder has moved')
  await expect(button(page, 'Save copy of parts/data.tex')).toBeVisible()
  await page.evaluate(() => { window.host.recoveryFailure = undefined })

  // Restoring opens both project tabs as unsaved edits without changing files on disk.
  await button(page, 'Restore').click()
  await expect(dialog).toBeHidden()
  await expect(source(page)).toHaveText('Recovered main content')
  await expect(status(page)).toHaveText('Unsaved changes')
  expect(await page.evaluate(() => window.host.files[0].text)).toBe('\\input{parts/data}\n')

  // Undo reverts cleanly to the disk version.
  await page.keyboard.press('Control+z')
  await expect(source(page)).toContainText('\\input{parts/data}')
  await expect(status(page)).toHaveText('Saved')

  // The second restored tab flags the external disk change and offers Reload from disk.
  await tab(page, 'data.tex').click()
  await expect(source(page)).toHaveText('Recovered chapter content')
  await expect(page.getByRole('alert')).toContainText('file on disk changed')
  await expect(button(page, 'Reload from disk')).toBeVisible()
  await button(page, 'Dismiss error').click()
  await mainFile(page).selectOption({ label: 'main.tex' })
  await button(page, 'Compile').click()
  await button(page, 'Trust and compile').click()
  await expect(page.getByRole('alert')).toContainText('file on disk changed')
  await expect(source(page)).toHaveText('Recovered chapter content')
  expect(await page.evaluate(() => window.host.files[1].text)).not.toContain('Recovered chapter')
  expect(await page.evaluate(() => window.host.jobs)).toHaveLength(0)
  await button(page, 'Save').click()
  await expect(status(page)).toHaveText('Saved')
  expect(await page.evaluate(() => window.host.files[1].text)).toContain('Recovered chapter')
})
