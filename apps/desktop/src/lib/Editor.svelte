<script lang="ts">
  import { tick } from 'svelte'
  import { MediaQuery } from 'svelte/reactivity'
  import PdfPreview from './PdfPreview.svelte'
  import type { Build } from './build.svelte'
  import { Braces, Check, Circle, LocateFixed, FileText, FolderOpen, ListTree, PanelLeft, Redo2, Search, Undo2, WrapText, X } from '@lucide/svelte'
  import ProjectFiles from './ProjectFiles.svelte'
  import type { PdfPoint, Project } from './desktop'
  import type { DocumentTab } from './tab.svelte'

  interface Props {
    tabs: DocumentTab[]
    active: DocumentTab | null
    project: Project | null
    build: Build
    showPdf: () => void
    reverse: (point: PdfPoint) => void
    labels: () => void
    open: (entry: number, main?: boolean) => void
    select: (tab: DocumentTab, focus?: boolean) => void
    close: () => void
  }

  let { tabs, active, project, build, open, select, close, showPdf, reverse, labels }: Props = $props()
  let side: HTMLElement | undefined = $state()
  let tablist: HTMLDivElement | undefined = $state()
  let preview: PdfPreview | undefined = $state()
  const wide = new MediaQuery('(min-width: 760px)')
  const spacious = new MediaQuery('(min-width: 1060px)')
  const pdfId = $derived(build.report?.pdfId)
  type Mode = 'Editor' | 'Split' | 'PDF'
  const modes: Mode[] = ['Editor', 'Split', 'PDF']
  let preference = $state<Mode>('Split')
  const mode = $derived(!pdfId || (preference === 'Split' && !wide.current) ? 'Editor' : preference)
  let showSidebar = $state(window.matchMedia('(min-width: 760px)').matches)
  const collapseSidebar = $derived(pdfId && preference === 'Split' && !spacious.current)
  const expanded = $derived(mode !== 'PDF' && (!active || (showSidebar && !collapseSidebar)))
  let panes: HTMLDivElement
  let ratio = $state(50)
  const split = $derived(mode === 'Split')
  const previous = $derived(build.stale || build.busy || build.report?.status !== 'success')
  const toggleLabel = $derived(project ? 'Toggle sidebar' : 'Toggle outline')
  const bibliography = $derived(active?.language === 'BibTeX')

  export function revealSource() {
    if (mode === 'PDF') preference = wide.current ? 'Split' : 'Editor'
  }

  export function pdfFocused() { return preview?.hasFocus() }
  export function pdfPosition() { return preview?.currentPoint() }

  export async function revealPoint(point: PdfPoint, valid: () => boolean) {
    if (mode === 'Editor') preference = wide.current ? 'Split' : 'PDF'
    await tick()
    return valid() && preview?.reveal(point, valid)
  }

  function resize(value: number) {
    ratio = Math.min(60, Math.max(40, Math.round(value)))
  }

  function resizeKey(event: KeyboardEvent) {
    if (event.key === 'ArrowLeft') resize(ratio - 2)
    else if (event.key === 'ArrowRight') resize(ratio + 2)
    else if (event.key === 'Home') resize(40)
    else if (event.key === 'End') resize(60)
    else return
    event.preventDefault()
  }

  function drag(event: PointerEvent & { currentTarget: HTMLElement }) {
    if (!event.currentTarget.hasPointerCapture(event.pointerId)) return
    const bounds = panes.getBoundingClientRect()
    resize(100 * (event.clientX - bounds.left) / bounds.width)
  }

  $effect(() => {
    const tab = active
    if (!tab || mode === 'PDF') return
    tab.measure()
    tablist?.querySelector('[aria-selected=true]')?.scrollIntoView({ block: 'nearest', inline: 'nearest' })
  })

  export function focusSidebar() {
    const first = side?.querySelector<HTMLElement>('select:enabled, button') ?? document.querySelector<HTMLButtonElement>('.toolbar button')
    first?.focus()
  }

  export function cycleFocus() {
    if (preview && mode !== 'Editor' && !preview.hasFocus() && (mode === 'PDF' || !active || active.hasFocus())) preview.focus()
    else if (active && !active.hasFocus() && mode !== 'PDF' && !preview?.hasFocus()) active.focus()
    else if (preview?.hasFocus() && !expanded && split) active?.focus()
    else focusSidebar()
  }

  async function tabKey(event: KeyboardEvent, index: number) {
    let next: number
    if (event.key === 'ArrowRight') next = (index + 1) % tabs.length
    else if (event.key === 'ArrowLeft') next = (index + tabs.length - 1) % tabs.length
    else if (event.key === 'Home') next = 0
    else if (event.key === 'End') next = tabs.length - 1
    else return
    event.preventDefault()
    select(tabs[next], false)
    await tick()
    tablist?.querySelector<HTMLButtonElement>('[aria-selected=true]')?.focus()
  }

  function label(tab: DocumentTab) {
    const { entry, name } = tab.file
    if (project && entry !== null && tabs.some(t => t !== tab && t.file.name === name)) {
      return project.files[entry].path
    }
    return name
  }
</script>

<div class={['workbench', { expanded }]}>
  {#if expanded}
    <aside bind:this={side} aria-label={project ? 'Project and outline' : 'Document outline'}>
      {#if project}
        <ProjectFiles {project} active={active?.file.entry ?? null} {open} building={build.busy} />
      {/if}
      {#if active}
        <h2><ListTree size={17} /> {bibliography ? 'Citation keys' : 'Outline'}</h2>
        <nav class="outline" aria-label={bibliography ? 'Citation keys' : 'Sections'}>
          {#each active.entries as entry (entry.line)}
            <button class="heading" aria-current={active.current === entry.line ? 'location' : undefined}
              style:padding-inline-start={12 + entry.level * 14 + 'px'} title={entry.title}
              onclick={() => active?.goTo(entry)}>
              <span>{entry.title}</span><small>{entry.line}</small>
            </button>
          {:else}
            <p>{bibliography ? 'Citation keys appear here as you add entries.' : 'Chapters and sections appear here as you write.'}</p>
          {/each}
        </nav>
      {/if}
    </aside>
  {/if}
  <div class={['panes', { split }]} bind:this={panes} style:--ratio={ratio + '%'}>
    <section class="source" id="source" aria-label="Source editor" hidden={mode === 'PDF'}>
      {#if active}
        <div class="editor-tools">
          <button class="icon" title={toggleLabel} aria-label={toggleLabel} aria-expanded={expanded}
            onclick={() => {
              showSidebar = !expanded
              if (showSidebar && collapseSidebar) preference = 'Editor'
            }}><PanelLeft size={17} /></button>
          <div class="tabs" role="tablist" aria-label="Open documents" bind:this={tablist}>
            {#each tabs as tab, index (tab.file.id)}
              <button type="button" class="file-tab" role="tab" id={'tab-' + tab.file.id}
                title={tab.file.path} aria-selected={active === tab} tabindex={active === tab ? 0 : -1}
                onclick={() => select(tab)} onkeydown={event => tabKey(event, index)}>
                <FileText size={16} /><span>{label(tab)}</span>
                {#if tab.dirty}<i class="dot"></i><span class="sr-only">Unsaved changes</span>{/if}
              </button>
            {/each}
          </div>
          <button class="icon" aria-label="Close document" title="Close document (Ctrl+W)" onclick={close}><X size={16} /></button>
          <span class="divider"></span>
          <button class="icon history" aria-label="Undo" title="Undo (Ctrl+Z)" disabled={!active.canUndo} onclick={() => active?.undo()}><Undo2 size={17} /></button>
          <button class="icon history" aria-label="Redo" title="Redo (Ctrl+Y)" disabled={!active.canRedo} onclick={() => active?.redo()}><Redo2 size={17} /></button>
          <button class="icon" aria-label="Label tools" title="Label tools (Ctrl+Space or F12)" onclick={labels}><Braces size={17} /></button>
          {#if pdfId}
            <button class="icon" aria-label="Show in PDF" title={previous ? 'Compile to refresh PDF navigation' : 'Show in PDF (Ctrl+J)'}
              disabled={previous} onclick={showPdf}><LocateFixed size={17} /></button>
          {/if}
          <button class="icon" aria-label="Wrap lines" title="Wrap lines" aria-pressed={active.wrap} onclick={() => active?.toggleWrap()}><WrapText size={17} /></button>
          <button class="icon" aria-label="Find and replace" title="Find and replace (Ctrl+F)" onclick={() => active?.find()}><Search size={17} /></button>
        </div>
      {:else}
        <div class="empty-project">
          <FolderOpen size={36} />
          <h1>{project?.name}</h1>
          <p>Open a source file from the sidebar to start editing.</p>
        </div>
      {/if}
      {#each tabs as tab (tab.file.id)}
        <div role="tabpanel" aria-labelledby={'tab-' + tab.file.id} hidden={active !== tab}
          class="editor-host" {@attach tab.mount}></div>
      {/each}
    </section>
    {#if split}
      <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions (An adjustable separator is a keyboard-operated widget.) -->
      <div role="separator" aria-orientation="vertical" aria-label="Source width" aria-controls="source"
        aria-valuenow={ratio} aria-valuemin={40} aria-valuemax={60} tabindex="0"
        onkeydown={resizeKey} onpointerdown={event => event.currentTarget.setPointerCapture(event.pointerId)}
        onpointermove={drag}></div>
    {/if}
    {#if pdfId}
      <div class="preview-pane" hidden={mode === 'Editor'}>
        <PdfPreview bind:this={preview} {pdfId} {previous} {reverse} />
      </div>
    {/if}
  </div>
</div>
{#if active || pdfId}
  <footer class="status">
    {#if active}
      <span class={['save-state', { changed: active.dirty }]} role="status">
        {#if active.dirty || active.saving}<Circle size={10} />{:else}<Check size={16} />{/if}
        {active.saving ? 'Saving…' : active.dirty ? 'Unsaved changes' : 'Saved'}
      </span>
    {/if}
    {#if pdfId}
      <div role="group" aria-label="View" class="view-modes">
        {#each modes as option}
          {#if option !== 'Split' || wide.current}
            <button aria-pressed={mode === option} onclick={() => preference = option}>{option}</button>
          {/if}
        {/each}
      </div>
    {/if}
    <div class="grow"></div>
    {#if active && mode !== 'PDF'}
      <span>Ln {active.line}, Col {active.column}</span>
      <span class="encoding">UTF-8{active.file.hasBom ? ' BOM' : ''}</span>
      <span class="encoding">{active.file.lineEnding}</span>
      <span class="language">{active.language}</span>
    {/if}
  </footer>
{/if}
