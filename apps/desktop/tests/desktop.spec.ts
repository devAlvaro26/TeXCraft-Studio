import { expect, test, type Page } from '@playwright/test'

interface Host {
  text: string
  cancelPicker: boolean
  invalidFile: boolean
  conflict: boolean
  pauseWrite: boolean
  finishWrite?: () => void
  closeWindow?: () => void
  destroyed: boolean
}

declare global {
  interface Window { host: Host }
}

// Only replace the native boundary. Svelte, CodeMirror, and close events run together.
test.beforeEach(async ({ page }) => {
  await page.addInitScript(() => {
    const host: Host = window.host = {
      text: '\\section{Introduction}\nFirst line\n\\subsection{Area}\nA = πr²\n',
      cancelPicker: false, invalidFile: false, conflict: false, pauseWrite: false, destroyed: false,
    }
    let id = 0
    let revision = 0
    Object.assign(window, {
      isTauri: true,
      __TAURI_INTERNALS__: {
        metadata: { currentWindow: { label: 'main' } },
        transformCallback: (callback: (event: unknown) => void) => () =>
          callback({ id: 1, event: 'tauri://close-requested', payload: null }),
        async invoke(command: string, args: Record<string, unknown>) {
          switch (command) {
            case 'plugin:event|listen':
              if (args.event === 'tauri://close-requested') host.closeWindow = args.handler as () => void
              return 1
            case 'plugin:window|destroy':
              host.destroyed = true
              return
            case 'open_document':
              if (host.cancelPicker) return null
              if (host.invalidFile) throw { code: 'format', message: 'Invalid UTF-8.' }
              break
            case 'open_example':
            case 'reload_document':
              break
            case 'close_document':
              return
            case 'save_document':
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
          return { id: ++id, revision, text: host.text, name, path: name, lineEnding: 'CRLF', hasBom: true }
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
