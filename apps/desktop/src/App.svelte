<script lang="ts">
  import { onMount, tick } from 'svelte'
  import { AlertTriangle, ArrowRight, BookOpen, FileText, Folder, FolderOpen, History, Info, Keyboard, Moon, Play, Save, ShieldCheck, Square, Sun, X } from '@lucide/svelte'
  import Editor from './lib/Editor.svelte'
  import { desktop, asFailure, ENGINES, engineLabel, type Diagnostic, type Failure, type LabelAction, type Navigation, type PdfPoint, type Project, type RecoveryDraft } from './lib/desktop'
  import { DocumentTab } from './lib/tab.svelte'
  import { Build } from './lib/build.svelte'
  import BuildPanel from './lib/BuildPanel.svelte'
  import mark from './mark.svg'
  import illustration from './workspace.svg'

  type Action = 'open' | 'folder' | 'example' | 'close' | 'closeProject' | 'quit' | 'reload'
  let project: Project | null = $state(null)
  let tabs: DocumentTab[] = $state.raw([])
  let active: DocumentTab | null = $state(null)
  let editor: Editor | undefined = $state()
  let ready = $state(false)
  let saving = $state(false)
  let switching = $state(false)
  let pending: Action | null = $state(null)
  let failure: Failure | null = $state(null)
  const error = $derived.by(() => failure ?? active?.error)
  const unsaved = $derived(tabs.filter(tab => tab.dirty))
  const affected = $derived.by(() => pending === 'close' && active ? [active] : unsaved)
  const affectedNames = $derived(affected.map(({ file }) =>
    project && file.entry !== null ? project.files[file.entry].path : file.name))
  const workspace = $derived.by(() => project?.id ?? active?.file.id ?? null)
  const build = new Build()
  let labelDialog: HTMLDialogElement
  let approvedLabels: number | null = $state(null)
  let navigationId = 0
  let trustDialog: HTMLDialogElement
  const target = $derived.by(() => project
    ? project.main === null ? '' : project.files[project.main].path
    : active && /\.(tex|ltx)$/i.test(active.file.name) ? active.file.name : '')
  let dark = $state(localStorage.getItem('theme') === 'dark')
  let confirmation: HTMLDialogElement
  let shortcuts: HTMLDialogElement
  let recoveryDialog: HTMLDialogElement
  let aboutDialog: HTMLDialogElement
  let version = $state('')
  let recoveryDrafts: RecoveryDraft[] = $state([])
  let failedGroup = $state<string | null>(null)
  let openButton: HTMLButtonElement | undefined = $state()
  let quitAfterSave = false

  interface RecoveryGroup {
    key: string
    title: string
    isProject: boolean
    missing: boolean
    drafts: RecoveryDraft[]
  }

  const recoveryGroups = $derived.by(() => {
    const groups: RecoveryGroup[] = []
    const projects = new Map<string, RecoveryGroup>()
    for (const draft of recoveryDrafts) {
      if (!draft.missing && draft.projectKey && draft.projectName) {
        let group = projects.get(draft.projectKey)
        if (!group) {
          group = { key: draft.projectKey, title: draft.projectName, isProject: true, missing: false, drafts: [] }
          projects.set(draft.projectKey, group)
          groups.push(group)
        }
        group.drafts.push(draft)
      } else {
        groups.push({ key: draft.id, title: draft.name, isProject: false, missing: draft.missing, drafts: [draft] })
      }
    }
    return groups
  })
  const keys = [
    ['Open folder', 'Ctrl+Shift+O'], ['Open file', 'Ctrl+O'],
    ['Switch tabs', 'Ctrl+Page Up / Down'], ['Save all', 'Ctrl+Shift+S'],
    ['Compile', 'Ctrl+Enter'], ['Source ↔ PDF', 'Ctrl+J'],
    ['Complete label', 'Ctrl+Space'], ['Go to definition', 'F12'],
    ['Save', 'Ctrl+S'], ['Close document', 'Ctrl+W'],
    ['Undo', 'Ctrl+Z'], ['Redo', 'Ctrl+Y'], ['Find and replace', 'Ctrl+F'],
    ['Switch focus', 'F6'], ['Keyboard shortcuts', 'F1'],
  ]

  onMount(() => {
    // Handle application shortcuts before the editor's keymap.
    function shortcut(event: KeyboardEvent) {
      if (event.isComposing || event.altKey || event.shiftKey || !workspace || switching) return
      if (confirmation.open || shortcuts.open || trustDialog.open || labelDialog.open || recoveryDialog.open || aboutDialog.open) return
      const key = event.key.toLowerCase()
      let run: () => void
      if (event.ctrlKey && key === 'enter') run = () => compile()
      else if (event.ctrlKey && key === 'j' && editor?.pdfFocused()) run = () => sync(editor?.pdfPosition(), true)
      else if (event.ctrlKey && key === 'j' && active) run = () => sync()
      else if (active?.hasFocus() && event.ctrlKey && key === ' ') run = () => labels('complete')
      else if (active?.hasFocus() && key === 'f12') run = () => labels('definition')
      else return
      event.preventDefault()
      event.stopPropagation()
      if (!event.repeat) run()
    }
    window.addEventListener('keydown', shortcut, true)
    let disposed = false
    const listening = desktop.onQuit(() => request('quit')).then(stop => {
      if (disposed) stop()
      else {
        void desktop.listRecovery().then(async drafts => {
          if (disposed || !drafts.length) return
          recoveryDrafts = drafts
          await tick()
          if (!disposed && !workspace && !document.querySelector('dialog[open]')) recoveryDialog.showModal()
        }).catch(reason => { failure = asFailure(reason) })
          .finally(() => { ready = true })
      }
      return stop
    }).catch(reason => { failure = asFailure(reason) })
    return () => {
      window.removeEventListener('keydown', shortcut, true)
      disposed = true
      void listening.then(stop => stop?.())
    }
  })

  function persistDraft(tab: DocumentTab) {
    if (!tabs.includes(tab)) return
    if (saving || switching) return tab.scheduleDraft()
    const { id, revision } = tab.file
    void desktop.saveRecoveryDraft(id, revision, tab.snapshot().toString()).catch(reason => {
      if (tabs.includes(tab) && tab.file.revision === revision) tab.error ??= asFailure(reason)
    })
  }

  async function showAbout() {
    aboutDialog.showModal()
    try {
      version = await desktop.version()
    } catch {
      version = 'unavailable'
    }
  }

  async function restoreGroup(group: RecoveryGroup) {
    if (workspace || switching || saving || build.busy) return
    failedGroup = null
    const ids = group.drafts.map(draft => draft.id)
    navigationId++
    switching = true
    failure = null
    try {
      const restored = await desktop.restoreRecovery(workspace, ids)
      build.reset()
      project = restored.project ? { ...restored.project, main: null } : null
      const opened = restored.documents.map(({ document, recoveredText, diskChanged }) => {
        const tab = new DocumentTab(document, build.edited, persistDraft, recoveredText)
        if (diskChanged) {
          tab.recoveryConflict = {
            code: 'conflict',
            message: 'The file on disk changed since the backup. Review this tab and use Save to overwrite the file, or reload from disk.',
          }
          tab.error = tab.recoveryConflict
        }
        return tab
      })
      tabs = opened
      active = opened[0] ?? null
      recoveryDrafts = recoveryDrafts.filter(draft => !ids.includes(draft.id))
      if (recoveryDialog.open) recoveryDialog.close()
    } catch (reason) {
      failedGroup = group.key
      failure = asFailure(reason)
    } finally {
      switching = false
      await restoreFocus()
    }
  }

  async function discardGroup(group: RecoveryGroup) {
    if (switching || saving) return
    switching = true
    const ids = group.drafts.map(draft => draft.id)
    failure = null
    try {
      await desktop.discardRecovery(ids)
      recoveryDrafts = recoveryDrafts.filter(draft => !ids.includes(draft.id))
      if (!recoveryDrafts.length && recoveryDialog.open) recoveryDialog.close()
    } catch (reason) {
      failure = asFailure(reason)
    } finally {
      switching = false
    }
  }

  async function exportRecovery(draft: RecoveryDraft) {
    if (switching || saving) return
    switching = true
    failure = null
    try {
      const saved = await desktop.exportRecovery(draft.id)
      if (saved) {
        recoveryDrafts = recoveryDrafts.filter(item => item.id !== draft.id)
        if (!recoveryDrafts.length && recoveryDialog.open) recoveryDialog.close()
      }
    } catch (reason) {
      failure = asFailure(reason)
    } finally {
      switching = false
    }
  }

  function toggleTheme() {
    dark = !dark
    localStorage.setItem('theme', dark ? 'dark' : 'light')
  }


  function compile(confirmed = false) {
    if (!workspace || switching || saving || build.busy) return
    if (!target) {
      failure = { code: 'main', message: project ? 'Choose the main document in the sidebar first.' : 'Open a .tex or .ltx document to compile.' }
      return
    }
    if (!build.trusted && !confirmed) {
      trustDialog.showModal()
      return
    }
    failure = null
    navigationId++
    active?.focus()
    build.start({
      workspace, main: project?.main ?? null, confirmed,
      async prepare() {
        const saved = !unsaved.length || await save(unsaved)
        if (!saved || unsaved.length) {
          if (!active?.error) failure = { code: 'changed', message: 'A file changed during save. Compile again to include your edits.' }
          return null
        }
        return tabs.map(tab => [tab.file.id, tab.file.revision])
      },
      failed(reason) {
        const tab = tabs.find(item => item.file.id === reason.documentId)
        if (tab) {
          tab.error = reason
          void select(tab)
        } else failure = reason
      },
    })
  }

  async function exportPdf(id: number) {
    if (switching || saving || build.busy) return
    switching = true
    failure = null
    try {
      await desktop.exportPdf(id)
    } catch (reason) {
      failure = asFailure(reason)
    } finally {
      switching = false
      await restoreFocus()
    }
  }

  async function select(tab: DocumentTab, focus = true) {
    failure = null
    navigationId++
    active = tab
    editor?.revealSource()
    await tick()
    if (focus && active === tab) tab.focus()
  }

  async function openEntry(entry: number, main = false) {
    if (!project || switching || saving || (main && build.busy)) return
    const folder = project
    navigationId++
    switching = true
    failure = null
    try {
      let tab = tabs.find(item => item.file.entry === entry)
      if (!tab) {
        tab = new DocumentTab(await desktop.openEntry(folder.id, entry), build.edited, persistDraft)
        tabs = [...tabs, tab]
      }
      active = tab
      if (main && folder.main !== entry) {
        folder.main = await desktop.setMain(folder.id, tab.file.id)
        build.reset(true)
      }
      editor?.revealSource()
      return tab
    } catch (reason) {
      failure = asFailure(reason)
    } finally {
      switching = false
      await restoreFocus()
    }
  }

  function sync(point?: PdfPoint, reverse = false) {
    if (saving || switching || build.busy) return
    const pdfId = build.report?.pdfId
    if (!pdfId || build.stale || build.report?.status !== 'success') {
      failure = { code: 'synctex', message: 'Compile the current source before navigating between the source and PDF.' }
    } else if (point) {
      void navigate({ ...point, kind: 'reverse', pdfId })
    } else if (!reverse && active) {
      void navigate({ kind: 'forward', pdfId, documentId: active.file.id, line: active.line })
    }
  }

  function labels(action: LabelAction, confirmed = false) {
    if (labelDialog.open) labelDialog.close()
    if (!active || saving || switching || build.busy) return
    active.focus()
    if (action === 'complete' && !active.labelRange()) {
      failure = { code: 'label', message: 'Place the cursor inside a reference such as \\ref{} to complete a label.' }
      return
    }
    if (confirmed) approvedLabels = workspace
    if (!build.trusted && approvedLabels !== workspace) {
      labelDialog.showModal()
      return
    }
    void navigate({
      kind: 'labels', action, documentId: active.file.id, line: active.line, character: active.column - 1,
      buffers: tabs.map(tab => [tab.file.id, tab.snapshot().toString()]), trust: true,
    })
  }

  async function navigate(request: Navigation) {
    if (!workspace) return
    failure = null
    const id = ++navigationId
    const current = active
    const bufferSet = tabs
    const snapshots = tabs.map(tab => tab.snapshot())
    const line = current?.line
    const column = current?.column
    const valid = () => id === navigationId && tabs === bufferSet && active === current
      && current?.line === line && current?.column === column
      && !switching && !saving && !build.busy && !document.querySelector('dialog[open]')
      && tabs.every((tab, i) => tab.snapshot() === snapshots[i])
    try {
      const match = await desktop.navigate(workspace, request)
      if (!valid()) return
      if (match.kind === 'source') {
        await jump(match)
      } else if (match.kind === 'page') {
        if (!await editor?.revealPoint(match, valid) && valid()) {
          failure = { code: 'preview', message: 'The matching PDF page is unavailable. Wait for the preview to load and try again.' }
        }
      } else if (match.labels.length) {
        await current?.suggest(match.labels, valid)
      } else {
        failure = { code: 'label', message: 'TexLab found no matching labels for this reference.' }
      }
    } catch (reason) {
      if (valid()) failure = asFailure(reason)
    }
  }

  async function jump({ target, line, character = 0 }: Pick<Diagnostic, 'line' | 'target'> & { character?: number }) {
    if (!target || switching || saving || build.busy) return
    failure = null
    const tab = target.kind === 'project' ? await openEntry(target.entry) : active
    if (!tab || active !== tab) return
    editor?.revealSource()
    await tick()
    if (active === tab && !tab.goToLine(line, character)) {
      failure = { code: 'line', message: 'This line is no longer in the document. Try navigating again after updating the source.' }
    }
  }

  async function restoreFocus() {
    await tick()
    if (active) active.focus()
    else if (editor) editor.focusSidebar()
    else openButton?.focus()
  }

  async function save(targets: DocumentTab[], explicit = false): Promise<boolean> {
    if (saving) return false
    // Compiling and saving a group must never resolve an external edit implicitly.
    const conflict = targets.find(tab => tab.recoveryConflict)
    if (!explicit && conflict?.recoveryConflict) {
      conflict.error = conflict.recoveryConflict
      await select(conflict)
      return false
    }
    // Capture all requested buffers before any write yields to later edits.
    const writes = targets.map(tab => ({ tab, snapshot: tab.snapshot() }))
    saving = true
    failure = null
    let completed = false
    try {
      for (const { tab, snapshot } of writes) {
        const { file } = tab
        tab.saving = true
        tab.error = null
        try {
          file.revision = await desktop.save(file.id, file.revision, snapshot.toString())
          tab.acknowledge(snapshot)
        } catch (reason) {
          tab.error = asFailure(reason)
          await select(tab)
          return false
        } finally {
          tab.saving = false
        }
      }
      completed = true
      return targets.every(tab => !tab.dirty)
    } finally {
      saving = false
      if (quitAfterSave) {
        quitAfterSave = false
        if (completed) request('quit')
      }
    }
  }

  function request(action: Action) {
    if (switching || confirmation.open) return
    if (labelDialog.open) {
      labelDialog.close()
      return
    }
    if (trustDialog.open) {
      trustDialog.close()
      return
    }
    if (shortcuts.open) {
      shortcuts.close()
      return
    }
    if (aboutDialog.open) {
      aboutDialog.close()
      return
    }
    if (recoveryDialog.open) {
      recoveryDialog.close()
      return
    }
    if (saving) {
      if (action === 'quit') quitAfterSave = true
      return
    }
    const warn = action === 'close' ? active?.dirty : unsaved.length > 0
    if (warn || action === 'reload') {
      pending = action
      confirmation.showModal()
    } else {
      void proceed(action)
    }
  }

  function confirmed(choice: 'cancel' | 'discard' | 'save') {
    // Capture the affected tabs before a second close request can arrive.
    const action = pending
    const targets = choice === 'save' ? affected : []
    pending = null
    confirmation.close()
    if (action && choice !== 'cancel') void proceed(action, targets)
  }

  async function proceed(action: Action, targets: DocumentTab[] = []) {
    navigationId++
    switching = true
    failure = null
    try {
      if (action !== 'close' || !project) await build.stop()
      if (targets.length && !(await save(targets))) return
      if (action === 'quit') {
        if (project) await desktop.closeProject(project.id)
        else if (active) await desktop.close(active.file.id)
        project = null
        active = null
        tabs = []
        build.reset()
        await desktop.quit()
      } else if (action === 'closeProject' && project) {
        await desktop.closeProject(project.id)
        build.reset()
        project = null
        active = null
        tabs = []
      } else if (action === 'close' && active) {
        await desktop.close(active.file.id)
        if (!project) build.reset()
        const index = tabs.indexOf(active)
        tabs = tabs.filter(tab => tab !== active)
        active = tabs[index] ?? tabs.at(-1) ?? null
      } else if (action === 'reload' && active) {
        const next = new DocumentTab(await desktop.reload(active.file.id), build.edited, persistDraft)
        if (project) build.edited()
        else build.reset()
        tabs = tabs.map(tab => tab === active ? next : tab)
        active = next
      } else if (action === 'folder') {
        const folder = await desktop.folder(workspace)
        if (!folder) return
        build.reset()
        project = { ...folder, main: null }
        tabs = []
        active = null
      } else if (action === 'example' || action === 'open') {
        const next = action === 'example' ? await desktop.example() : await desktop.open(workspace)
        // Keep the entire workspace intact until the replacement has been validated.
        if (!next) return
        project = null
        build.reset()
        active = new DocumentTab(next, build.edited, persistDraft)
        tabs = [active]
      }
    } catch (reason) {
      failure = asFailure(reason)
    } finally {
      switching = false
      await restoreFocus()
    }
  }

  function handleKeys(event: KeyboardEvent) {
    if (event.defaultPrevented || event.isComposing || event.altKey) return
    const mod = event.ctrlKey || event.metaKey
    const key = event.key.toLowerCase()
    if (key === 'f5' || (mod && key === 'r')) {
      event.preventDefault()
      return
    }
    if (!ready || switching || confirmation.open || shortcuts.open || trustDialog.open || labelDialog.open || recoveryDialog.open || aboutDialog.open) return
    if (key === 'f1') shortcuts.showModal()
    else if (key === 'f6' && editor) editor.cycleFocus()
    else if (mod && !event.shiftKey && key === 'f' && active) {
      editor?.revealSource()
      void tick().then(() => active?.find())
    } else if (mod && key === 'o') request(event.shiftKey ? 'folder' : 'open')
    else if (mod && active && (key === 'pagedown' || key === 'pageup')) {
      const offset = key === 'pagedown' ? 1 : -1
      void select(tabs[(tabs.indexOf(active) + tabs.length + offset) % tabs.length])
    } else if (mod && key === 's') {
      if (event.shiftKey && unsaved.length) void save(unsaved)
      else if (active?.dirty) void save([active], true)
    } else if (mod && key === 'w' && active) request('close')
    else return
    event.preventDefault()
  }
</script>

<svelte:window onkeydown={handleKeys} ondrop={event => event.preventDefault()} />
<svelte:head>
  <title>{active ? (unsaved.length ? '• ' : '') + active.file.name + ' — ' : ''}TeXCraft Studio</title>
</svelte:head>

<div class={['window', { dark }]}>
  <header class="toolbar">
    <div class="brand"><img src={mark} width="32" height="32" alt="" /><span>TeXCraft Studio</span></div>
    {#if project}
      <div class="project-name"><Folder size={17} /><span title={project.name}>{project.name}</span>
        <button class="icon" title="Close project" aria-label="Close project" disabled={saving || switching}
          onclick={() => request('closeProject')}><X size={15} /></button>
      </div>
    {/if}
    <div class="grow"></div>
    {#if active || project}
      <button class="button quiet" disabled={saving || switching} aria-label="Open folder" title="Open folder (Ctrl+Shift+O)" onclick={() => request('folder')}>
        <FolderOpen size={17} /><span>Open folder</span>
      </button>
      <button class="button quiet" disabled={saving || switching} aria-label="Open file" title="Open file (Ctrl+O)" onclick={() => request('open')}>
        <FileText size={17} /><span>Open file</span>
      </button>
      <button class="button quiet" disabled={!active?.dirty || saving || switching} aria-label="Save" title="Save (Ctrl+S)"
        onclick={() => { if (active) { active.focus(); void save([active], true) } }}><Save size={16} /><span>Save</span></button>
      <label class="sr-only" for="build-engine">LaTeX engine</label>
      <select id="build-engine" class="engine-select" title="LaTeX engine"
        disabled={saving || switching || build.busy} bind:value={build.engine}>
        {#each ENGINES as option}
          <option value={option.id}>{option.label}</option>
        {/each}
      </select>
      {#if build.busy}
        <button class="button danger compile" disabled={build.phase === 'canceling'} aria-label="Cancel build"
          title="Cancel build" onclick={() => { active?.focus(); void build.stop() }}><Square size={14} />Cancel</button>
      {:else}
        <button class="button primary compile" disabled={saving || switching} aria-label="Compile" title="Compile (Ctrl+Enter)"
          onclick={() => compile()}><Play size={16} />Compile</button>
      {/if}
      <span class="divider"></span>
    {/if}
    <button class="icon" aria-label="Keyboard shortcuts" title="Keyboard shortcuts (F1)" onclick={() => shortcuts.showModal()}>
      <Keyboard size={19} />
    </button>
    <button class="icon" aria-label="About TeXCraft Studio" title="About and licenses" onclick={showAbout}>
      <Info size={18} />
    </button>
    <button class="icon" aria-label={dark ? 'Use light theme' : 'Use dark theme'} title={dark ? 'Use light theme' : 'Use dark theme'} onclick={toggleTheme}>
      {#if dark}<Sun size={18} />{:else}<Moon size={18} />{/if}
    </button>
  </header>

  {#if error}
    <div class="notice" role="alert">
      <AlertTriangle size={17} />
      <span>{error.message}</span>
      {#if error.code === 'conflict'}
        <button class="link" onclick={() => request('reload')}>Reload from disk</button>
      {/if}
      <button class="icon" aria-label="Dismiss error" onclick={() => { if (failure) failure = null; else if (active) active.error = null }}><X size={15}/></button>
    </div>
  {/if}

  <main inert={switching}>
    {#if active || project}
      {#key workspace}
        <Editor bind:this={editor} {tabs} {active} {project} {build}
          showPdf={() => sync()} reverse={point => sync(point, true)} labels={() => labelDialog.showModal()}
          open={openEntry} {select} close={() => request('close')} />
      {/key}
    {:else}
      <section class="welcome" aria-labelledby="welcome-title">
        <div class="intro">
          <img class="illustration" src={illustration} alt="" />
          <h1 id="welcome-title">Open a LaTeX project</h1>
          <p>Choose a project folder or edit a single file.</p>
          <div class="open-actions">
            <button bind:this={openButton} class="button primary choose" disabled={!ready} onclick={() => request('folder')}>
              <FolderOpen size={19} /> Open folder
            </button>
            <button class="button secondary choose" disabled={!ready} onclick={() => request('open')}>
              <FileText size={18} /> Open file
            </button>
          </div>
          <button class="example" title="Open an editable example in your local app data folder"
            disabled={!ready} onclick={() => request('example')}>
            <BookOpen size={16} /> Open example <ArrowRight size={15} />
          </button>
          {#if recoveryDrafts.length}
            <button class="recovery-banner" disabled={!ready} onclick={() => recoveryDialog.showModal()}>
              <History size={16} /> Recover unsaved changes ({recoveryDrafts.length})
            </button>
          {/if}
        </div>
      </section>
    {/if}
  </main>

  <BuildPanel {build} {target} {project} {jump} {exportPdf} retry={() => compile()} />

  <dialog bind:this={labelDialog} aria-labelledby="labels-title">
    <div class="dialog-top">
      <h1 id="labels-title">Label tools</h1>
      <button class="icon" aria-label="Close label tools" onclick={() => labelDialog.close()}><X size={18}/></button>
    </div>
    <p>Place the cursor inside a reference to complete its label or open its definition.</p>
    {#if !build.trusted && approvedLabels !== workspace}
      <p>Choosing an action allows local TexLab to read this workspace and unsaved buffers for this session. Only use it with sources you trust.</p>
    {/if}
    <div class="label-actions">
      <button onclick={() => labels('complete', true)}>Complete label <kbd>Ctrl+Space</kbd></button>
      <button onclick={() => labels('definition', true)}>Go to definition <kbd>F12</kbd></button>
    </div>
  </dialog>

  <dialog bind:this={trustDialog} aria-labelledby="trust-title" aria-describedby="trust-message">
    <div class="dialog-icon"><ShieldCheck size={21}/></div>
    <h1 id="trust-title">Trust and compile this {project ? 'project' : 'document'}?</h1>
    <p id="trust-message">TeXCraft Studio will save modified files and run local LaTeX tools ({engineLabel(build.engine)}) on <strong>{target}</strong>.
      These tools can read and write files on your computer. Only continue if you trust the source and its included files.</p>
    <p>This choice lasts until you close or replace the {project ? 'project' : 'document'}.</p>
    <div class="actions">
      <button class="button secondary" onclick={() => trustDialog.close()}>Cancel</button>
      <button class="button primary" onclick={() => { trustDialog.close(); compile(true) }}>Trust and compile</button>
    </div>
  </dialog>

  <dialog bind:this={confirmation} oncancel={() => pending = null} aria-labelledby="confirm-title" aria-describedby="confirm-message">
    <div class="dialog-icon"><FileText size={21}/></div>
    <h1 id="confirm-title">{pending === 'reload' ? 'Reload from disk?' : 'Save your changes?'}</h1>
    <p id="confirm-message">
      {#if pending === 'reload'}
        Reloading replaces your edits with the version on disk.
      {:else}
        You have unsaved changes in {new Intl.ListFormat('en-US').format(affectedNames)}.
      {/if}
    </p>
    <div class="actions">
      <button class="button secondary" onclick={() => confirmed('cancel')}>Cancel</button>
      {#if pending === 'reload'}
        <button class="button danger" onclick={() => confirmed('discard')}>Discard and reload</button>
      {:else}
        <button class="button discard" onclick={() => confirmed('discard')}>{affected.length > 1 ? 'Discard all' : 'Discard'}</button>
        <button class="button primary" onclick={() => confirmed('save')}>{affected.length > 1 ? 'Save all' : 'Save'}</button>
      {/if}
    </div>
  </dialog>
  <dialog bind:this={shortcuts} aria-labelledby="shortcut-title">
    <div class="dialog-top">
      <h1 id="shortcut-title">Keyboard shortcuts</h1>
      <button class="icon" aria-label="Close shortcuts" onclick={() => shortcuts.close()}><X size={18}/></button>
    </div>
    <dl>
      {#each keys as [label, key]}
        <div><dt>{label}</dt><dd><kbd>{key}</kbd></dd></div>
      {/each}
    </dl>
    <p>Use Tab to move out of the editor. Press Esc to dismiss a dialog.</p>
  </dialog>

  <dialog bind:this={recoveryDialog} class="wide-dialog" aria-labelledby="recovery-title">
    <div class="dialog-top">
      <h1 id="recovery-title">Recover unsaved changes</h1>
      <button class="icon" aria-label="Close recovery dialog" onclick={() => recoveryDialog.close()}><X size={18}/></button>
    </div>
    <p>TeXCraft Studio found unsaved edits from a previous session. Restoring opens them as unsaved changes without modifying your original files on disk.</p>
    {#if failure}<p role="alert">{failure.message}</p>{/if}
    <div class="recovery-list">
      {#each recoveryGroups as group (group.key)}
        <div class="recovery-group">
          <div class="recovery-meta">
            <strong>{group.isProject ? group.title : group.drafts[0].name}</strong>
            {#if failedGroup === group.key}
              {#each group.drafts as draft (draft.id)}
                <button class="link recovery-copy" disabled={switching} onclick={() => exportRecovery(draft)}>Save copy of {draft.path}</button>
              {/each}
            {:else if group.isProject}
              <span>{group.drafts.map(d => d.path).join(', ')}</span>
            {:else}
              <span>{group.drafts[0].path}</span>
            {/if}
            {#if group.missing}
              <span class="recovery-badge danger">Original file missing</span>
            {:else if group.drafts.some(d => d.diskChanged)}
              <span class="recovery-badge warning">Changed on disk since backup</span>
            {/if}
          </div>
          <div class="recovery-actions">
            {#if group.missing}
              <button class="button primary" disabled={switching} onclick={() => exportRecovery(group.drafts[0])}>Save copy</button>
            {:else}
              <button class="button primary" disabled={switching} onclick={() => restoreGroup(group)}>Restore</button>
            {/if}
            <button class="button discard" disabled={switching} onclick={() => discardGroup(group)}>Discard</button>
          </div>
        </div>
      {/each}
    </div>
  </dialog>

  <dialog bind:this={aboutDialog} class="wide-dialog" aria-labelledby="about-title">
    <div class="dialog-top">
      <h1 id="about-title">About TeXCraft Studio</h1>
      <button class="icon" aria-label="Close about dialog" onclick={() => aboutDialog.close()}><X size={18}/></button>
    </div>
    <p>{#if version}<strong>Version {version}</strong> — {/if}Offline local LaTeX editor for desktop computers. Editing and compiling work locally without an account or cloud service.</p>
    <p>TeXCraft Studio is free software distributed under the GNU General Public License, version 3 (GPL-3.0). It is provided WITHOUT ANY WARRANTY; see the <code>LICENSE</code> file included with the source distribution for details.</p>
    <div class="about-licenses">
      <h2>Bundled open-source components</h2>
      <ul>
        <li><strong>Frontend runtime</strong>: Svelte, CodeMirror 6, Lezer, Tauri JS API (MIT / Apache-2.0), PDF.js (Apache-2.0), and Lucide icons (ISC).</li>
        <li><strong>Rust desktop host</strong>: Tauri, Serde, tempfile, url, process-wrap, and supporting crates (MIT, Apache-2.0, BSD-3-Clause, Zlib, Unicode-3.0), plus transitive MPL-2.0 crates (<code>cssparser</code>, <code>cssparser-macros</code>, <code>dtoa-short</code>, <code>option-ext</code>, <code>selectors</code>) compatible with GPL-3.0.</li>
        <li><strong>External local tools</strong> (installed separately): MiKTeX or TeX Live, <code>latexmk</code>, Perl, SyncTeX, and optional TexLab.</li>
      </ul>
    </div>
  </dialog>
</div>
