<script lang="ts">
  import { ChevronRight, FileText, Folder, Pin } from '@lucide/svelte'
  import type { Project } from './desktop'

  interface Props {
    project: Project
    active: number | null
    building: boolean
    open: (entry: number, main?: boolean) => void
  }

  let { project, active, building, open }: Props = $props()
  interface FolderNode {
    folders: Map<string, FolderNode>
    files: { name: string, entry: number }[]
  }

  function buildTree(files: Project['files']) {
    const root: FolderNode = { folders: new Map(), files: [] }
    files.forEach(({ path }, entry) => {
      const parts = path.split('/')
      const name = parts.pop()!
      let folder = root
      for (const part of parts) {
        if (!folder.folders.has(part)) folder.folders.set(part, { folders: new Map(), files: [] })
        folder = folder.folders.get(part)!
      }
      folder.files.push({ name, entry })
    })
    return root
  }

  const tree = $derived(buildTree(project.files))
  const mains = $derived(project.files.flatMap((file, entry) => file.mainEligible ? [entry] : []))

  function chooseMain(event: Event & { currentTarget: HTMLSelectElement }) {
    const entry = Number(event.currentTarget.value)
    // Keep the confirmed selection visible if the new file fails validation.
    event.currentTarget.value = String(project.main ?? '')
    open(entry, true)
  }
</script>

{#snippet branch(node: FolderNode)}
  {#each node.folders as [name, folder] (name)}
    <details open>
      <summary title={name}><ChevronRight size={14} /><Folder size={15} /><span>{name}</span></summary>
      <div class="branch">{@render branch(folder)}</div>
    </details>
  {/each}
  {#each node.files as file (file.entry)}
    <button class="project-file" title={project.files[file.entry].path}
      aria-current={active === file.entry ? 'page' : undefined} onclick={() => open(file.entry)}>
      <FileText size={15} /><span>{file.name}</span>
      {#if project.main === file.entry}<small><Pin size={12} /> Main</small>{/if}
    </button>
  {/each}
{/snippet}

<div class="main-picker">
  <label for="main-file">Main document</label>
  <select id="main-file" value={String(project.main ?? '')} disabled={building || !mains.length}
    title={project.main === null ? 'Choose the main document' : project.files[project.main].path} onchange={chooseMain}>
    <option value="" disabled>{mains.length ? 'Choose a file…' : 'No .tex or .ltx files'}</option>
    {#each mains as entry}
      <option value={String(entry)}>{project.files[entry].path}</option>
    {/each}
  </select>
</div>
<nav class="file-tree" aria-label="Project files">
  {@render branch(tree)}
</nav>
