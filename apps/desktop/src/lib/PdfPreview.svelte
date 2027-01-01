<script lang="ts">
  import { onDestroy, tick, untrack } from 'svelte'
  import { ChevronLeft, ChevronRight, Minus, Plus, RotateCw, Scaling } from '@lucide/svelte'
  import type { PDFDocumentLoadingTask, PDFDocumentProxy } from 'pdfjs-dist'
  import { toPdf, toScreen } from './coordinates'
  import { desktop, asFailure, type PdfPoint } from './desktop'
  import type { Size, paint } from './pdf'

  interface Preview {
    id: number
    task: PDFDocumentLoadingTask
    pdf: PDFDocumentProxy
    first: Size
    draw: typeof paint
    size: typeof import('./pdf').pageSize
  }

  let { pdfId, previous, reverse }: {
    pdfId: number, previous: boolean, reverse: (point: PdfPoint) => void
  } = $props()
  let rotation = $state(0)
  let marker = $state<PdfPoint | null>(null)
  let container: HTMLDivElement
  let viewport: HTMLDivElement
  let width = $state(0)
  let height = $state(0)
  let zoom = $state<number | null>(null)
  let loaded = $state.raw<Preview>()
  let error = $state('')
  let retry = $state(0)
  let measured = $state<Record<number, Size>>({})
  const count = $derived(loaded?.pdf.numPages ?? 0)
  const outdated = $derived(loaded && (previous || loaded.id !== pdfId))
  const gap = 16

  export function focus() { viewport.focus() }
  export function hasFocus() { return container.contains(document.activeElement) }

  $effect(() => {
    const id = pdfId
    retry
    marker = null
    error = ''
    let canceled = false
    let pending: PDFDocumentLoadingTask | undefined

    async function open() {
      const [data, { loadPdf, pageSize, paint }] = await Promise.all([desktop.readPreview(id), import('./pdf')])
      if (canceled) return
      pending = loadPdf(data)
      const pdf = await pending.promise
      const first = pageSize(await pdf.getPage(1))
      if (canceled) return
      const old = loaded
      measured = {}
      loaded = { id, task: pending, pdf, first, draw: paint, size: pageSize }
      pending = undefined
      await tick()
      await old?.task.destroy()
    }

    void open().catch(reason => {
      if (canceled) return
      const failure = asFailure(reason)
      error = failure.code === 'preview' ? failure.message : 'Could not load the PDF preview. Retry or export the PDF.'
      void pending?.destroy()
      pending = undefined
    })
    return () => {
      canceled = true
      void pending?.destroy()
    }
  })
  onDestroy(() => { void loaded?.task.destroy() })

  // Reserve space using the first sheet until a nearby page reports its own size.
  const layout = $derived.by(() => {
    const pages = []
    let top = gap
    let widest = width
    if (loaded && width > 0) {
      for (let number = 1; number <= count; number++) {
        const size = measured[number] ?? loaded.first
        const angle = (size.rotation + rotation) % 360
        const across = angle % 180 ? size.height : size.width
        const down = angle % 180 ? size.width : size.height
        const scale = zoom === null ? Math.max(1, width - gap * 2) / across : zoom * 96 / 72
        const w = across * scale
        const h = down * scale
        pages.push({ number, top, scale, width: w, height: h, rotation: angle })
        widest = Math.max(widest, w + gap * 2)
        top += h + gap
      }
    }
    return { pages, height: top, width: widest }
  })
  let scroll = $state(0)
  const nearby = $derived(layout.pages.filter(page =>
    page.top + page.height >= scroll - height * .5 && page.top <= scroll + height * 1.5))
  let selected = $state(1)
  const current = $derived(layout.pages[selected - 1])
  const percent = $derived(Math.round((current?.scale ?? 1) * 75))

  function record(number: number, size: Size) {
    const old = measured[number] ?? loaded?.first
    if (size.width !== old?.width || size.height !== old.height || size.rotation !== old.rotation) measured[number] = size
  }

  // Anchor the reading position to a page, including across fit-width changes and hidden panes.
  let reading = { offset: 0, center: .5 }
  function remember(number?: number) {
    if (!width || !height || !viewport.clientWidth) return
    const moved = scroll !== viewport.scrollTop
    scroll = viewport.scrollTop
    // At low zoom, multiple page buttons can lead to the same scroll position.
    // Only infer a page from the viewport when the reader scrolls vertically.
    if (number) selected = number
    else if (moved) {
      const middle = scroll + height / 2
      const page = nearby.find(page => page.top + page.height > middle) ?? nearby.at(-1)
      if (page) selected = page.number
    }
    if (current) {
      reading = {
        offset: Math.max(0, scroll - current.top + gap) / current.height,
        center: (viewport.scrollLeft + width / 2) / layout.width,
      }
    }
  }
  $effect(() => {
    const { pages, width: total } = layout
    const anchor = pages[Math.min(untrack(() => selected), pages.length) - 1]
    if (!anchor) return
    viewport.scrollTop = anchor.top - gap + reading.offset * anchor.height
    viewport.scrollLeft = reading.center * total - width / 2
    untrack(() => remember(anchor.number))
  })

  const spot = $derived(marker && !outdated && layout.pages[marker.page - 1]
    ? toScreen(layout.pages[marker.page - 1], marker) : null)

  export async function reveal(point: PdfPoint, valid: () => boolean) {
    const view = loaded
    if (!view || outdated || point.page < 1 || point.page > count) return false
    const size = view.size(await view.pdf.getPage(point.page))
    if (loaded !== view || !valid()) return false
    record(point.page, size)
    // An editor-only view has just made this pane visible.
    width = viewport.clientWidth
    height = viewport.clientHeight
    await tick()
    const page = layout.pages[point.page - 1]
    if (!page || loaded !== view || outdated || !valid()) return false
    const { x, y } = toScreen(page, point)
    if (x < 0 || y < 0 || x > page.width || y > page.height) return false
    marker = point
    viewport.scrollTop = page.top + Math.max(-gap, y - height / 2)
    const targetX = (layout.width - page.width) / 2 + x
    const centered = (layout.width - width) / 2
    viewport.scrollLeft = Math.min(targetX - 24, Math.max(centered, targetX - width + 24))
    remember(point.page)
    focus()
    return true
  }

  export function currentPoint() {
    if (!current || outdated) return
    const left = viewport.scrollLeft - (layout.width - current.width) / 2
    if (spot && marker?.page === current.number && spot.x >= left && spot.x <= left + width
        && current.top + spot.y >= scroll && current.top + spot.y <= scroll + height) return marker
    return toPdf(current, left + width / 2,
      scroll + height / 2 - current.top)
  }

  function locate(event: PointerEvent) {
    if (!event.ctrlKey || event.button !== 0 || outdated || !(event.target instanceof Element)) return
    const node = event.target.closest<HTMLElement>('.sheet')
    if (!node) return
    const page = layout.pages[Number(node.dataset.page) - 1]
    if (!page) return
    event.preventDefault()
    const rect = node.getBoundingClientRect()
    reverse(toPdf(page, event.clientX - rect.left, event.clientY - rect.top))
  }

  function go(number: number) {
    const page = layout.pages[number - 1]
    if (!page) return
    viewport.scrollTop = page.top - gap
    remember(number)
  }

  function changePage(input: HTMLInputElement) {
    go(input.valueAsNumber)
    input.value = String(current?.number ?? 1)
  }

  function changeZoom(delta: number) {
    zoom = Math.min(400, Math.max(25, percent + delta)) / 100
  }
</script>

<div class="pdf" bind:this={container}>
  <div class="pdf-tools" role="group" aria-label="PDF controls">
    <button class="icon" aria-label="Previous page" title="Previous page" disabled={!current || current.number === 1}
      onclick={() => go((current?.number ?? 1) - 1)}><ChevronLeft size={17} /></button>
    <input type="number" aria-label="Page number" min="1" max={count} disabled={!current}
      value={current?.number ?? 1} onchange={event => changePage(event.currentTarget)}
      onkeydown={event => { if (event.key === 'Enter') changePage(event.currentTarget) }} />
    <span>of {count || '–'}</span>
    <button class="icon" aria-label="Next page" title="Next page" disabled={!current || current.number === count}
      onclick={() => go((current?.number ?? 1) + 1)}><ChevronRight size={17} /></button>
    <div class="grow"></div>
    <button class="icon" title="Zoom out" aria-label="Zoom out" disabled={!current || percent <= 25}
      onclick={() => changeZoom(-10)}><Minus size={16}/></button>
    <span class="zoom">{current ? percent + '%' : '–'}</span>
    <button class="icon" title="Zoom in" aria-label="Zoom in" disabled={!current || percent >= 400}
      onclick={() => changeZoom(10)}><Plus size={16}/></button>
    <button class="icon" title="Fit to width" aria-label="Fit to width" aria-pressed={zoom === null}
      onclick={() => zoom = null}><Scaling size={16}/></button>
    <button class="icon" title={'Rotate clockwise (' + rotation + '°)'} aria-label="Rotate clockwise"
      disabled={!current} onclick={() => rotation = (rotation + 90) % 360}><RotateCw size={16}/></button>
  </div>
  {#if error}
    <div class="preview-error" role="alert">{error}<button onclick={() => retry++}>Retry</button></div>
  {/if}
  {#if outdated || (!error && loaded?.id !== pdfId)}
    <div class="pdf-note" role="status">{outdated ? 'Previous PDF' : 'Loading PDF…'}</div>
  {/if}
  <!-- svelte-ignore a11y_no_noninteractive_tabindex (F6 and keyboard scrolling need a focusable viewport.) -->
  <div class="pdf-scroll" bind:this={viewport} bind:clientWidth={width} bind:clientHeight={height}
    role="region" aria-label="PDF preview" tabindex="0" onpointerdown={locate}
    title="Ctrl+click to go to source. Ctrl+J uses the highlighted point or the center of the page." onscroll={() => remember()}>
    <div class="sheets" style:width={layout.width + 'px'} style:height={layout.height + 'px'}>
      {#if loaded}
        {#each nearby as page (page.number)}
          <div class="sheet" data-page={page.number} role="group" aria-label={'Page ' + page.number}
            style:top={page.top + 'px'} style:width={page.width + 'px'} style:height={page.height + 'px'}>
            <div class="page-content"
              style:width={(page.rotation % 180 ? page.height : page.width) + 'px'}
              style:height={(page.rotation % 180 ? page.width : page.height) + 'px'}
              style:transform={'translate(-50%, -50%) rotate(' + page.rotation + 'deg)'}
              {@attach node => loaded?.draw(node, loaded.pdf.getPage(page.number), page.scale, size => record(page.number, size))}>
            </div>
            {#if spot && marker?.page === page.number}
              <span class="sync-point" role="img" aria-label="Source position" style:left={spot.x + 'px'} style:top={spot.y + 'px'}></span>
            {/if}
          </div>
        {/each}
      {/if}
    </div>
  </div>
</div>

<style>
  .pdf { container-type: inline-size; position: relative; display: flex; flex-direction: column; height: 100%; font-size: 13px }
  .pdf-tools {
    display: flex; align-items: center; gap: 3px; flex: none; min-height: 46px; padding-inline: 10px;
    border-bottom: 1px solid var(--line); font-variant-numeric: tabular-nums; color: var(--muted);
    overflow: auto;
  }
  @container (max-width: 380px) {
    .pdf .pdf-tools { gap: 1px; padding-inline: 3px }
    .pdf-tools .icon { min-width: 26px }
    .pdf-tools input { width: 35px }
  }
  .pdf-tools > span { white-space: nowrap }
  .zoom { min-width: 39px; text-align: center; color: var(--ink); font-weight: 600 }
  input {
    width: 42px; border: 1px solid var(--line); background: var(--bg); color: var(--ink);
    text-align: center; border-radius: 5px; height: 27px; margin-right: 3px;
  }
  input::-webkit-inner-spin-button { appearance: none }
  .preview-error { padding: 6px 12px; color: var(--danger); background: var(--error-bg) }
  .preview-error button { margin-left: 8px; text-decoration: underline }
  .pdf-note {
    position: absolute; z-index: 1; top: 54px; right: 24px; padding: 3px 9px;
    background: var(--selected); color: var(--accent); border: 1px solid var(--accent);
    pointer-events: none; font-size: 12px; font-weight: 600; border-radius: 5px;
  }
  .pdf-scroll {
    overflow: auto; overflow-anchor: none; overscroll-behavior: contain; flex: 1;
    background: var(--viewer); outline-offset: -3px; scrollbar-gutter: stable;
  }
  .sheets { position: relative }
  .sheet {
    position: absolute; inset-inline: 0; margin-inline: auto; background: white; color: #192b35;
    box-shadow: 0 1px 5px #142b3830; overflow: clip; color-scheme: only light;
  }
  .page-content { position: absolute; top: 50%; left: 50% }
  .sync-point {
    pointer-events: none; position: absolute; transform: translate(-50%, -50%); border-radius: 50%;
    width: 22px; height: 22px; background: #15a88742; border: 2px solid #096859; box-shadow: 0 0 0 3px #ffffffc9;
  }
  .sheet :global(canvas) { width: 100%; height: 100%; display: block }
  /* PDF.js supplies glyph positions and font metrics in the text layer. */
  .sheet :global(.pdf-text) {
    position: absolute; inset: 0; line-height: 1; text-size-adjust: none; transform-origin: 0 0;
    --min-font-size: 1;
  }
  .sheet :global(.pdf-text :is(span, br)) {
    position: absolute; color: transparent; cursor: text; user-select: text; white-space: pre;
    transform-origin: 0 0;
    font-size: calc(var(--total-scale-factor) * var(--min-font-size) * var(--font-height));
    transform: rotate(var(--rotate, 0deg)) scaleX(var(--scale-x, 1)) scale(calc(1 / var(--min-font-size)));
  }
  .sheet :global(.pdf-text ::selection) { background: #3279c94a }
</style>
