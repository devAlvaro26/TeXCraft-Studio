<script lang="ts">
  import { AlertTriangle, CheckCircle2, ChevronDown, ChevronUp, CircleStop, Download, Terminal } from '@lucide/svelte'
  import type { Build } from './build.svelte'

  let { build, target, exportPdf, retry }: {
    build: Build
    target: string
    exportPdf: (id: number) => void
    retry: () => void
  } = $props()
  let expanded = $state(false)
  const report = $derived(build.report)
  const problem = $derived(!build.busy && (report?.status === 'failed' || report?.status === 'setup'))
  const previous = $derived(build.stale || report?.status !== 'success')
  const labels = {
    idle: '', saving: 'Saving changes…', checking: 'Checking MiKTeX, Perl, and latexmk…',
    compiling: 'Compiling', canceling: 'Canceling build…',
  }
</script>

{#if build.busy || report}
  <section class={['build-panel', { problem }]} aria-label="Build output">
    <div class="build-summary">
      <div class="build-result" role="status">
        {#if build.busy}
          <progress aria-label="Build in progress"></progress>
          <span>{labels[build.phase]}{build.phase === 'compiling' ? ' ' + target + '…' : ''}</span>
        {:else if report}
          {#if problem}<AlertTriangle size={16} />
          {:else if report.status === 'canceled'}<CircleStop size={16} />
          {:else}<CheckCircle2 size={16} />{/if}
          <span>{report.message}{report.status === 'success' && build.stale ? ' · Source changed since build' : ''}</span>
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
