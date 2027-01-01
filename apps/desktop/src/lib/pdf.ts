import { AnnotationMode, getDocument, GlobalWorkerOptions, TextLayer, type PDFPageProxy, type RenderTask } from 'pdfjs-dist'
import worker from 'pdfjs-dist/build/pdf.worker.min.mjs?url'

GlobalWorkerOptions.workerSrc = worker

export function loadPdf(data: ArrayBuffer) {
  return getDocument({ data, useWorkerFetch: false, useWasm: false })
}

export interface Size { width: number, height: number, rotation: number }

export function pageSize(page: PDFPageProxy): Size {
  const { width, height } = page.getViewport({ scale: 1, rotation: 0 })
  return { width, height, rotation: page.rotate }
}

// Each attachment owns its own canvas. Canceled work cannot paint a newer revision.
export function paint(node: HTMLElement, request: Promise<PDFPageProxy>, scale: number,
  measured: (size: Size) => void) {
  let canceled = false
  let page: PDFPageProxy | undefined
  let render: RenderTask | undefined
  let layer: TextLayer | undefined
  const canvas = document.createElement('canvas')
  canvas.setAttribute('aria-hidden', 'true')
  const text = document.createElement('div')
  text.className = 'pdf-text'
  node.replaceChildren(canvas, text)

  async function draw() {
    page = await request
    if (canceled) return
    measured(pageSize(page))
    const viewport = page.getViewport({ scale, rotation: 0 })
    const { width, height } = viewport
    // Limit the backing store independently of CSS zoom on high-DPI displays.
    const density = Math.min(window.devicePixelRatio, 8192 / Math.max(width, height),
      Math.sqrt(12_000_000 / (width * height)))
    canvas.width = Math.ceil(width * density)
    canvas.height = Math.ceil(height * density)
    render = page.render({
      canvas, viewport, transform: [density, 0, 0, density, 0, 0],
      annotationMode: AnnotationMode.DISABLE,
    })
    await render.promise
    if (canceled) return
    text.style.setProperty('--total-scale-factor', String(scale * page.userUnit))
    layer = new TextLayer({ container: text, viewport, textContentSource: page.streamTextContent() })
    await layer.render()
  }

  void draw().catch(() => {
    if (canceled) return
    if (layer) text.remove()
    else node.textContent = 'Could not render this page. Export the PDF to inspect it.'
  })
  return () => {
    canceled = true
    render?.cancel()
    layer?.cancel()
    page?.cleanup()
    canvas.width = 0
    node.replaceChildren()
  }
}
