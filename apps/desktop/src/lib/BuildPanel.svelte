<script lang="ts">
  import { AlertTriangle, CheckCircle2, ChevronDown, ChevronUp, CircleStop, Download, Terminal } from '@lucide/svelte'
  import { engineLabel, type Diagnostic, type Project } from './desktop'
  import type { Build } from './build.svelte'

  let { build, target, project, jump, exportPdf, retry }: {
    project: Project | null
    jump: (diagnostic: Diagnostic) => void
    build: Build
    target: string
    exportPdf: (id: number) => void
    retry: () => void
  } = $props()
  let expanded = $state(false)
  const report = $derived(build.report)
  const problem = $derived(!build.busy && (report?.status === 'failed' || report?.status === 'setup'))
  const diagnostics = $derived(report?.diagnostics ?? [])
  const previous = $derived(build.stale || report?.status !== 'success')
  const completed = $derived(!build.busy && report?.status === 'success' ? report : null)
  const citation = $derived(completed?.unresolvedCitation)
  const rejected = $derived(completed?.rejectedIndexEntries ?? 0)
  const warning = $derived(!!citation || rejected > 0)
  const engineChanged = $derived(report?.status === 'success' && report.engine !== build.engine)
  const summary = $derived([
    report?.message,
    citation && `Unresolved citation “${citation}”`,
    rejected > 0 && `MakeIndex rejected ${rejected} ${rejected === 1 ? 'entry' : 'entries'}`,
    report?.status === 'success' && build.stale && 'Source changed since build',
    engineChanged && 'Engine changed since build',
  ].filter(Boolean).join(' · '))

  function describe(error: Diagnostic) {
    const file = error.target?.kind === 'project' ? project?.files[error.target.entry]?.path : null
    return (file ?? error.file) + ' · line ' + error.line + ' · ' + error.message
  }

  const labels = $derived({
    idle: '',
    saving: 'Saving changes…',
    checking: `Checking ${engineLabel(build.engine)}, latexmk, and TeX tools…`,
    compiling: `Compiling ${target} with ${engineLabel(build.engine)}…`,
    canceling: 'Canceling build…',
  })
</script>

{#if build.busy || report}
  <section class={['build-panel', { problem }]} aria-label="Build output">
    <div class="build-summary">
      <div class={['build-result', { warning }]}>
        <span class="sr-only" role="status">{!build.busy && report
          ? diagnostics.length ? summary + ' · ' + describe(diagnostics[0]) : summary
          : labels[build.phase]}</span>
        {#if build.busy}
          <progress aria-label="Build in progress"></progress>
          <span>{labels[build.phase]}</span>
        {:else if report}
          {#if problem || warning}<AlertTriangle size={16} aria-hidden="true" />
          {:else if report.status === 'canceled'}<CircleStop size={16} />
          {:else}<CheckCircle2 size={16} />{/if}
          {#if diagnostics.length}
            <div class="diagnostics">
              {#each diagnostics as error}
                {#if error.target}
                  <button class="diagnostic" title="Go to source" onclick={() => jump(error)}>{describe(error)}</button>
                {:else}
                  <span>{describe(error)}</span>
                {/if}
              {/each}
            </div>
          {:else}
            <span>{summary}</span>
          {/if}
        {/if}
      </div>
      {#if report && !build.busy}
        {#if report.status === 'setup'}
          <button onclick={retry}>Retry</button>
        {/if}
        {#if report.pdfId !== null}
          <button title="Save a copy to a new file" onclick={() => report?.pdfId != null && exportPdf(report.pdfId)}>
            <Download size={15} />{previous ? 'Export previous PDF' : 'Export PDF'}
          </button>
        {/if}
        {#if report.log}
          <button aria-expanded={expanded} onclick={() => expanded = !expanded}>
            <Terminal size={15} /> Build log
            {#if expanded}<ChevronDown size={14} />{:else}<ChevronUp size={14} />{/if}
          </button>
        {/if}
      {/if}
    </div>
    {#if expanded && !build.busy && report?.log}
      <textarea readonly aria-label="Build log output" spellcheck="false" value={report.log}></textarea>
    {/if}
  </section>
{/if}
