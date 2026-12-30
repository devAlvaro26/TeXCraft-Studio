<script lang="ts">
  import { onMount, tick } from 'svelte'
  import { AlertTriangle, ArrowRight, BookOpen, FileText, Folder, FolderOpen, Keyboard, Moon, Save, Sun, X } from '@lucide/svelte'
  import Editor from './lib/Editor.svelte'
  import { desktop, asFailure, type Failure, type Project } from './lib/desktop'
  import { DocumentTab } from './lib/tab.svelte'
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
  let dark = $state(localStorage.getItem('theme') === 'dark')
  let confirmation: HTMLDialogElement
  let shortcuts: HTMLDialogElement
  let openButton: HTMLButtonElement | undefined = $state()
  let quitAfterSave = false
  const keys = [
    ['Open folder', 'Ctrl+Shift+O'], ['Open file', 'Ctrl+O'],
    ['Switch tabs', 'Ctrl+Page Up / Down'], ['Save all', 'Ctrl+Shift+S'],
    ['Save', 'Ctrl+S'], ['Close document', 'Ctrl+W'],
    ['Undo', 'Ctrl+Z'], ['Redo', 'Ctrl+Y'], ['Find and replace', 'Ctrl+F'],
    ['Switch focus', 'F6'], ['Keyboard shortcuts', 'F1'],
  ]

  onMount(() => {
    let disposed = false
    const listening = desktop.onQuit(() => request('quit')).then(stop => {
      if (disposed) stop()
      else ready = true
      return stop
    }).catch(reason => { failure = asFailure(reason) })
    return () => {
      disposed = true
      void listening.then(stop => stop?.())
    }
  })

  function toggleTheme() {
    dark = !dark
    localStorage.setItem('theme', dark ? 'dark' : 'light')
  }


  async function select(tab: DocumentTab, focus = true) {
    failure = null
    active = tab
    await tick()
    if (focus && active === tab) tab.focus()
  }

  async function openEntry(entry: number, main = false) {
    if (!project || switching || saving) return
    const folder = project
    switching = true
    failure = null
    try {
      let tab = tabs.find(item => item.file.entry === entry)
      if (!tab) {
        tab = new DocumentTab(await desktop.openEntry(folder.id, entry))
        tabs = [...tabs, tab]
      }
      active = tab
      if (main) folder.main = await desktop.setMain(folder.id, tab.file.id)
    } catch (reason) {
      failure = asFailure(reason)
    } finally {
      switching = false
      await restoreFocus()
    }
  }

  async function restoreFocus() {
    await tick()
    if (active) active.focus()
    else if (editor) editor.focusSidebar()
    else openButton?.focus()
  }

  async function save(targets: DocumentTab[]): Promise<boolean> {
    if (saving) return false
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
    if (shortcuts.open) {
      shortcuts.close()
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
    switching = true
    failure = null
    try {
      if (targets.length && !(await save(targets))) return
      if (action === 'quit') {
        await desktop.quit()
      } else if (action === 'closeProject' && project) {
        await desktop.closeProject(project.id)
        project = null
        active = null
        tabs = []
      } else if (action === 'close' && active) {
        await desktop.close(active.file.id)
        const index = tabs.indexOf(active)
        tabs = tabs.filter(tab => tab !== active)
        active = tabs[index] ?? tabs.at(-1) ?? null
      } else if (action === 'reload' && active) {
        const next = new DocumentTab(await desktop.reload(active.file.id))
        tabs = tabs.map(tab => tab === active ? next : tab)
        active = next
      } else if (action === 'folder') {
        const folder = await desktop.folder(workspace)
        if (!folder) return
        project = { ...folder, main: null }
        tabs = []
        active = null
      } else if (action === 'example' || action === 'open') {
        const next = action === 'example' ? await desktop.example() : await desktop.open(workspace)
        // Keep the entire workspace intact until the replacement has been validated.
        if (!next) return
        project = null
        active = new DocumentTab(next)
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
    if (!ready || switching || confirmation.open || shortcuts.open) return
    if (key === 'f1') shortcuts.showModal()
    else if (key === 'f6' && editor) editor.cycleFocus()
    else if (mod && !event.shiftKey && key === 'f' && active) active.find()
    else if (mod && key === 'o') request(event.shiftKey ? 'folder' : 'open')
    else if (mod && active && (key === 'pagedown' || key === 'pageup')) {
      const offset = key === 'pagedown' ? 1 : -1
      void select(tabs[(tabs.indexOf(active) + tabs.length + offset) % tabs.length])
    } else if (mod && key === 's') {
      if (event.shiftKey && unsaved.length) void save(unsaved)
      else if (active?.dirty) void save([active])
    } else if (mod && key === 'w' && active) request('close')
    else return
    event.preventDefault()
  }
</script>

<svelte:window onkeydown={handleKeys} ondrop={event => event.preventDefault()} />
<svelte:head>
  <title>{active ? (unsaved.length ? '• ' : '') + active.file.name + ' — ' : ''}TexCraft Studio</title>
</svelte:head>

<div class={['window', { dark }]}>
  <header class="toolbar">
    <div class="brand"><img src={mark} width="32" height="32" alt="" /><span>TexCraft Studio</span></div>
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
      <button class="button primary" disabled={!active?.dirty || saving || switching} aria-label="Save" title="Save (Ctrl+S)"
        onclick={() => { if (active) { active.focus(); void save([active]) } }}><Save size={16} /><span>Save</span></button>
      <span class="divider"></span>
    {/if}
    <button class="icon" aria-label="Keyboard shortcuts" title="Keyboard shortcuts (F1)" onclick={() => shortcuts.showModal()}>
      <Keyboard size={19} />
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
      {#key project?.id}
        <Editor bind:this={editor} {tabs} {active} {project} open={openEntry} {select} close={() => request('close')} />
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
        </div>
      </section>
    {/if}
  </main>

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
</div>
