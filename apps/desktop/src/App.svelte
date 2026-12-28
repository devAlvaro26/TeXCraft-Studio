<script lang="ts">
  import { onMount, tick } from 'svelte'
  import { AlertTriangle, ArrowRight, BookOpen, FileText, FolderOpen, Keyboard, Moon, Save, Sun, X } from '@lucide/svelte'
  import Editor from './lib/Editor.svelte'
  import { desktop, asFailure, type Failure, type OpenedDocument } from './lib/desktop'
  import mark from './mark.svg'
  import illustration from './workspace.svg'

  type Action = 'open' | 'example' | 'close' | 'quit' | 'reload'
  let active: OpenedDocument | null = $state(null)
  let editor: Editor | undefined = $state()
  let dirty = $state(false)
  let ready = $state(false)
  let saving = $state(false)
  let switching = $state(false)
  let pending: Action | null = $state(null)
  let error: Failure | null = $state(null)
  let dark = $state(localStorage.getItem('theme') === 'dark')
  let confirmation: HTMLDialogElement
  let shortcuts: HTMLDialogElement
  let openButton: HTMLButtonElement | undefined = $state()
  let quitAfterSave = false
  const keys = [
    ['Open file', 'Ctrl+O'], ['Save', 'Ctrl+S'], ['Close document', 'Ctrl+W'],
    ['Undo', 'Ctrl+Z'], ['Redo', 'Ctrl+Y'], ['Find and replace', 'Ctrl+F'],
    ['Switch focus', 'F6'], ['Keyboard shortcuts', 'F1'],
  ]

  onMount(() => {
    let disposed = false
    const listening = desktop.onQuit(() => request('quit')).then(stop => {
      if (disposed) stop()
      else ready = true
      return stop
    }).catch(reason => { error = asFailure(reason) })
    return () => {
      disposed = true
      void listening.then(stop => stop?.())
    }
  })

  function toggleTheme() {
    dark = !dark
    localStorage.setItem('theme', dark ? 'dark' : 'light')
  }

  async function save(): Promise<boolean> {
    if (!active || !editor || saving) return false
    const snapshot = editor.snapshot()
    saving = true
    error = null
    try {
      active.revision = await desktop.save(active.id, active.revision, snapshot.toString())
      // The buffer can keep changing while Rust writes the captured revision.
      editor.acknowledge(snapshot)
      return !dirty
    } catch (reason) {
      error = asFailure(reason)
      return false
    } finally {
      saving = false
      if (quitAfterSave) {
        quitAfterSave = false
        if (!error) request('quit')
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
    if (active && (dirty || action === 'reload')) {
      pending = action
      confirmation.showModal()
    } else {
      void proceed(action, false)
    }
  }

  function confirmed(choice: 'cancel' | 'discard' | 'save') {
    // A queued close event can arrive after the next prompt has already opened.
    const action = pending
    pending = null
    confirmation.close()
    if (action && choice !== 'cancel') {
      void proceed(action, choice === 'save')
    }
  }

  async function proceed(action: Action, saveFirst: boolean) {
    switching = true
    error = null
    try {
      if (saveFirst && !(await save())) return
      if (action === 'quit') {
        await desktop.quit()
        return
      }
      if (action === 'close' && active) {
        await desktop.close(active.id)
        active = null
      } else {
        const next = action === 'example' ? await desktop.example()
          : action === 'reload' && active ? await desktop.reload(active.id)
          : await desktop.open(active?.id ?? null)
        // Canceling the picker keeps even the edits the user offered to discard.
        if (!next) return
        active = next
      }
      dirty = false
    } catch (reason) {
      error = asFailure(reason)
    } finally {
      switching = false
      await tick()
      if (editor) editor.focus()
      else openButton?.focus()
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
    else if (mod && !event.shiftKey && key === 'f' && editor) editor.find()
    else if (mod && !event.shiftKey && key === 'o') request('open')
    else if (mod && key === 's') {
      if (dirty && !saving) void save()
    } else if (mod && key === 'w' && active) request('close')
    else return
    event.preventDefault()
  }
</script>

<svelte:window onkeydown={handleKeys} ondrop={event => event.preventDefault()} />
<svelte:head>
  <title>{active ? (dirty ? '• ' : '') + active.name + ' — ' : ''}TexCraft Studio</title>
</svelte:head>

<div class={['window', { dark }]}>
  <header class="toolbar">
    <div class="brand"><img src={mark} width="32" height="32" alt="" /><span>TexCraft Studio</span></div>
    <div class="grow"></div>
    {#if active}
      <button class="button quiet" disabled={saving || switching} aria-label="Open file" title="Open file (Ctrl+O)" onclick={() => request('open')}>
        <FolderOpen size={17} /><span>Open</span>
      </button>
      <button class="button primary" disabled={!dirty || saving || switching} aria-label="Save" title="Save (Ctrl+S)"
        onclick={() => { editor?.focus(); void save() }}><Save size={16} /><span>Save</span></button>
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
      <button class="icon" aria-label="Dismiss error" onclick={() => error = null}><X size={15}/></button>
    </div>
  {/if}

  <main inert={switching}>
    {#if active}
      {#key active.id}
        <Editor bind:this={editor} file={active} bind:dirty {saving} close={() => request('close')} />
      {/key}
    {:else}
      <section class="welcome" aria-labelledby="welcome-title">
        <div class="intro">
          <img class="illustration" src={illustration} alt="" />
          <h1 id="welcome-title">Open a LaTeX document</h1>
          <p>Choose a local file to start editing.</p>
          <button bind:this={openButton} class="button primary choose" disabled={!ready} onclick={() => request('open')}>
            <FolderOpen size={19} /> Open file <kbd>Ctrl O</kbd>
          </button>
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
    <p id="confirm-message">{pending === 'reload' ? 'Reloading replaces your edits with the version on disk.' : 'You have unsaved changes in ' + active?.name + '.'}</p>
    <div class="actions">
      <button class="button secondary" onclick={() => confirmed('cancel')}>Cancel</button>
      {#if pending === 'reload'}
        <button class="button danger" onclick={() => confirmed('discard')}>Discard and reload</button>
      {:else}
        <button class="button discard" onclick={() => confirmed('discard')}>Discard</button>
        <button class="button primary" onclick={() => confirmed('save')}>Save</button>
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
