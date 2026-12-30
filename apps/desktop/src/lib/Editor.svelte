<script lang="ts">
  import { tick } from 'svelte'
  import { Check, Circle, FileText, FolderOpen, ListTree, PanelLeft, Redo2, Search, Undo2, WrapText, X } from '@lucide/svelte'
  import ProjectFiles from './ProjectFiles.svelte'
  import type { Project } from './desktop'
  import type { DocumentTab } from './tab.svelte'

  interface Props {
    tabs: DocumentTab[]
    active: DocumentTab | null
    project: Project | null
    building: boolean
    open: (entry: number, main?: boolean) => void
    select: (tab: DocumentTab, focus?: boolean) => void
    close: () => void
  }

  let { tabs, active, project, building, open, select, close }: Props = $props()
  let side: HTMLElement | undefined = $state()
  let tablist: HTMLDivElement | undefined = $state()
  let showSidebar = $state(window.matchMedia('(min-width: 760px)').matches)
  const expanded = $derived(showSidebar || !active)
  const toggleLabel = $derived(project ? 'Toggle sidebar' : 'Toggle outline')

  $effect(() => {
    const tab = active
    if (!tab) return
    tab.measure()
    tablist?.querySelector('[aria-selected=true]')?.scrollIntoView({ block: 'nearest', inline: 'nearest' })
  })

  export function focusSidebar() {
    const first = side?.querySelector<HTMLElement>('select:enabled, button') ?? document.querySelector<HTMLButtonElement>('.toolbar button')
    first?.focus()
  }

  export function cycleFocus() {
    if (active && !active.hasFocus()) active.focus()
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
        <ProjectFiles {project} active={active?.file.entry ?? null} {open} {building} />
      {/if}
      {#if active}
        <h2><ListTree size={17} /> Outline</h2>
        <nav class="outline" aria-label="Sections">
          {#each active.entries as entry (entry.line)}
            <button class="heading" aria-current={active.current === entry.line ? 'location' : undefined}
              style:padding-inline-start={12 + entry.level * 14 + 'px'} title={entry.title}
              onclick={() => active?.goTo(entry)}>
              <span>{entry.title}</span><small>{entry.line}</small>
            </button>
          {:else}
            <p>Chapters and sections appear here as you write.</p>
          {/each}
        </nav>
      {/if}
    </aside>
  {/if}
  <section class="source" aria-label="Source editor">
    {#if active}
      <div class="editor-tools">
        <button class="icon" title={toggleLabel} aria-label={toggleLabel} aria-expanded={expanded}
          onclick={() => showSidebar = !expanded}><PanelLeft size={17} /></button>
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
</div>
{#if active}
  <footer class="status">
    <span class={['save-state', { changed: active.dirty }]} role="status">
      {#if active.dirty || active.saving}<Circle size={10} />{:else}<Check size={16} />{/if}
      {active.saving ? 'Saving…' : active.dirty ? 'Unsaved changes' : 'Saved'}
    </span>
    <div class="grow"></div>
    <span>Ln {active.line}, Col {active.column}</span>
    <span class="encoding">UTF-8{active.file.hasBom ? ' BOM' : ''}</span>
    <span class="encoding">{active.file.lineEnding}</span>
    <span class="language">LaTeX</span>
  </footer>
{/if}
