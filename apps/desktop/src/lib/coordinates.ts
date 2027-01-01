import type { PdfPoint } from './desktop'

// SyncTeX points start at the upper left of an unrotated sheet. All viewport
// lengths are CSS pixels. Only the renderer accounts for the device pixel ratio.
interface Sheet {
  number: number
  width: number
  height: number
  scale: number
  rotation: number
}

export function toScreen(sheet: Sheet, point: PdfPoint) {
  const x = point.x * sheet.scale
  const y = point.y * sheet.scale
  switch (sheet.rotation) {
    case 90: return { x: sheet.width - y, y: x }
    case 180: return { x: sheet.width - x, y: sheet.height - y }
    case 270: return { x: y, y: sheet.height - x }
    default: return { x, y }
  }
}

export function toPdf(sheet: Sheet, x: number, y: number): PdfPoint {
  const { width, height, scale, number: page } = sheet
  x = Math.max(0, Math.min(x, width))
  y = Math.max(0, Math.min(y, height))
  switch (sheet.rotation) {
    case 90: return { page, x: y / scale, y: (width - x) / scale }
    case 180: return { page, x: (width - x) / scale, y: (height - y) / scale }
    case 270: return { page, x: (height - y) / scale, y: x / scale }
    default: return { page, x: x / scale, y: y / scale }
  }
}
