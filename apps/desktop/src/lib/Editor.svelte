<script lang="ts">
  import { onMount } from 'svelte'
  import { Compartment, type Text } from '@codemirror/state'
  import { EditorView } from '@codemirror/view'
  import { undo, redo, undoDepth, redoDepth } from '@codemirror/commands'
  import { openSearchPanel } from '@codemirror/search'
  import { Check, Circle, FileText, ListTree, PanelLeft, Redo2, Search, Undo2, WrapText, X } from '@lucide/svelte'
  import { createEditor, outline, type Heading } from './editor'
  import type { OpenedDocument } from './desktop'

  interface Props {
    file: OpenedDocument
    dirty: boolean
    saving: boolean
    close: () => void
  }

  let { file, dirty = $bindable(), saving, close }: Props = $props()
  let mount: HTMLDivElement
  let view: EditorView
  let saved: Text
  let side: HTMLElement | undefined = $state()
  let showOutline = $state(window.matchMedia('(min-width: 760px)').matches)
  let wrap = $state(true)
  let canUndo = $state(false)
  let canRedo = $state(false)
  let line = $state(1)
  let column = $state(1)
  let entries: Heading[] = $state.raw([])
  let current = $derived(entries.filter(entry => entry.line <= line).at(-1)?.line)
  let timer: ReturnType<typeof setTimeout>
  const wrapping = new Compartment()

  function update(editor: EditorView, changed: boolean) {
    const { state } = editor
    const head = state.selection.main.head
    const row = state.doc.lineAt(head)
    line = row.number
    column = head - row.from + 1
    canUndo = undoDepth(state) > 0
    canRedo = redoDepth(state) > 0
    if (changed) {
      dirty = !state.doc.eq(saved)
      clearTimeout(timer)
      timer = setTimeout(() => { entries = outline(state.doc) }, 200)
    }
  }

  onMount(() => {
    view = createEditor(mount, file.text, wrapping, update)
    saved = view.state.doc
    entries = outline(saved)
    view.focus()
    return () => {
      clearTimeout(timer)
      view.destroy()
    }
  })

  export function snapshot() { return view.state.doc }
  export function acknowledge(doc: Text) {
    saved = doc
    dirty = !view.state.doc.eq(saved)
  }
  export function focus() { view.focus() }
  export function find() { openSearchPanel(view) }
  export function cycleFocus() {
    if (!view.hasFocus) return focus()
    const first = side?.querySelector('button') ?? document.querySelector<HTMLButtonElement>('.toolbar button')
    first?.focus()
  }

  function goTo(entry: Heading) {
    const row = view.state.doc.line(Math.min(entry.line, view.state.doc.lines))
    view.dispatch({ selection: { anchor: row.from }, scrollIntoView: true })
    view.focus()
  }

  function toggleWrap() {
    wrap = !wrap
    view.dispatch({ effects: wrapping.reconfigure(wrap ? EditorView.lineWrapping : []) })
    view.focus()
  }
</script>

<div class={['workbench', { expanded: showOutline }]}>
  {#if showOutline}
    <aside bind:this={side} aria-label="Document outline">
      <h2><ListTree size={17} /> Outline</h2>
      <nav aria-label="Sections">
        {#each entries as entry (entry.line)}
          <button class="heading" aria-current={current === entry.line ? 'location' : undefined}
            style:padding-inline-start={12 + entry.level * 14 + 'px'} title={entry.title}
            onclick={() => goTo(entry)}>
            <span>{entry.title}</span><small>{entry.line}</small>
          </button>
        {:else}
          <p>Chapters and sections appear here as you write.</p>
        {/each}
      </nav>
    </aside>
  {/if}
  <section class="source" aria-label="Source editor">
    <div class="editor-tools">
      <button class="icon" title="Toggle outline" aria-label="Toggle outline" aria-expanded={showOutline}
        onclick={() => showOutline = !showOutline}><PanelLeft size={17} /></button>
      <div class="file-tab" title={file.path}>
        <FileText size={16} /><span>{file.name}</span>
        {#if dirty}<i class="dot" aria-label="Unsaved changes"></i>{/if}
        <button class="icon" aria-label="Close document" title="Close document (Ctrl+W)" onclick={close}><X size={15} /></button>
      </div>
      <div class="grow"></div>
      <button class="icon history" aria-label="Undo" title="Undo (Ctrl+Z)" disabled={!canUndo} onclick={() => { undo(view); focus() }}><Undo2 size={17} /></button>
      <button class="icon history" aria-label="Redo" title="Redo (Ctrl+Y)" disabled={!canRedo} onclick={() => { redo(view); focus() }}><Redo2 size={17} /></button>
      <button class="icon" aria-label="Wrap lines" title="Wrap lines" aria-pressed={wrap} onclick={toggleWrap}><WrapText size={17} /></button>
      <button class="icon" aria-label="Find and replace" title="Find and replace (Ctrl+F)" onclick={find}><Search size={17} /></button>
    </div>
    <div class="editor-host" bind:this={mount}></div>
  </section>
</div>
<footer class="status">
  <span class={['save-state', { changed: dirty }]} role="status">
    {#if dirty || saving}<Circle size={10} />{:else}<Check size={16} />{/if}
    {saving ? 'Saving…' : dirty ? 'Unsaved changes' : 'Saved'}
  </span>
  <div class="grow"></div>
  <span>Ln {line}, Col {column}</span>
  <span class="encoding">UTF-8{file.hasBom ? ' BOM' : ''}</span>
  <span class="encoding">{file.lineEnding}</span>
  <span class="language">LaTeX</span>
</footer>
