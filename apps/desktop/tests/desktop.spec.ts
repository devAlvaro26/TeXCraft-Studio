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
  jobs: { main: unknown, trust: unknown, revisions: unknown }[]
  finishBuild?: (status: string) => void
  exported?: number
  lateProgress?: () => void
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
      jobs: [],
      text: '\\section{Introduction}\nFirst line\n\\subsection{Area}\nA = πr²\n',
      cancelPicker: false, invalidFile: false, conflict: false, pauseWrite: false, destroyed: false,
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
              const { main, trust, revisions } = args
              const buildId = host.jobs.push({ main, trust, revisions })
              const progress = args.progress as { onmessage: (event: unknown) => void }
              progress.onmessage({ buildId, phase: 'compiling' })
              if (buildId === 1) host.lateProgress = () => progress.onmessage({ buildId, phase: 'checking' })
              const status = await new Promise<string>(resolve => { host.finishBuild = resolve })
              if (status === 'success') pdfId = buildId
              const message = status === 'setup' ? 'Install Perl and check PATH.' :
                status === 'success' ? 'PDF ready' : status === 'canceled' ? 'Build canceled' : 'Build failed'
              return { status, message, pdfId, log: '<em>Untrusted log</em>' }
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
            case 'open_project':
              if (host.cancelPicker) return null
              project = ++id
              entries.clear()
              host.main = null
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
            case 'close_document':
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
    { main: 0, revisions: [[2, 1], [3, 1]], trust: true },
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
