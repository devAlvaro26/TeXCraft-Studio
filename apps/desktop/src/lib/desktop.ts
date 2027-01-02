import { Channel, invoke, isTauri } from '@tauri-apps/api/core'
import { getCurrentWindow } from '@tauri-apps/api/window'

export interface OpenedDocument {
  id: number
  entry: number | null
  name: string
  path: string
  text: string
  revision: number
  lineEnding: 'CRLF' | 'LF'
  hasBom: boolean
}

export interface Project {
  id: number
  name: string
  files: { path: string, mainEligible: boolean }[]
  main: number | null
}

export interface RecoveryDraft {
  id: string
  name: string
  path: string
  projectKey: string | null
  projectName: string | null
  diskChanged: boolean
  missing: boolean
  savedAt: number
}

export interface RestoredDocument {
  document: OpenedDocument
  recoveredText: string
  diskChanged: boolean
}

export interface RestoredWorkspace {
  project: Omit<Project, 'main'> | null
  documents: RestoredDocument[]
}

export interface Failure {
  code: string
  message: string
  documentId?: number
}

export interface PdfPoint { page: number, x: number, y: number }
export type LabelAction = 'complete' | 'definition'
export type Navigation =
  | { kind: 'forward', pdfId: number, documentId: number, line: number }
  | ({ kind: 'reverse', pdfId: number } & PdfPoint)
  | { kind: 'labels', documentId: number, action: LabelAction, line: number, character: number,
      buffers: [number, string][], trust: boolean }

export type Destination =
  | ({ kind: 'page' } & PdfPoint)
  | { kind: 'source', target: NonNullable<Diagnostic['target']>, line: number, character: number }
  | { kind: 'labels', labels: string[] }

export interface Diagnostic {
  file: string
  line: number
  message: string
  target: { kind: 'project', entry: number } | { kind: 'standalone' } | null
}

export type Engine = 'pdflatex' | 'xelatex' | 'lualatex'

export const ENGINES: readonly { id: Engine, label: string }[] = [
  { id: 'pdflatex', label: 'pdfLaTeX' },
  { id: 'xelatex', label: 'XeLaTeX' },
  { id: 'lualatex', label: 'LuaLaTeX' },
]

export function engineLabel(engine: Engine) {
  return ENGINES.find(item => item.id === engine)?.label ?? engine
}

export interface BuildReport {
  diagnostics: Diagnostic[]
  unresolvedCitation: string | null
  rejectedIndexEntries: number
  status: 'success' | 'failed' | 'setup' | 'canceled'
  engine: Engine
  distribution: string | null
  incremental: boolean
  passes: number
  durationMs: number
  message: string
  log: string
  pdfId: number | null
}

interface Progress {
  buildId: number
  phase: 'checking' | 'compiling'
}

export function asFailure(error: unknown): Failure {
  if (typeof error === 'object' && error && 'message' in error) {
    return {
      code: 'code' in error ? String(error.code) : 'desktop',
      message: String(error.message),
      documentId: 'documentId' in error ? Number(error.documentId) : undefined,
    }
  }
  return { code: 'desktop', message: String(error) }
}

// Paths returned to the frontend are display text only. All commands refer
// to the document selected by the native host, never to a user-supplied path.
export const desktop = {
  version: () => invoke<string>('app_version'),
  build: (workspace: number, main: number | null, engine: Engine, revisions: [number, number][], trust: boolean,
    notify: (progress: Progress) => void) =>
    invoke<BuildReport>('start_build', { workspace, main, engine, revisions, trust, progress: new Channel<Progress>(notify) }),
  cancelBuild: (buildId: number) => invoke<void>('cancel_build', { buildId }),
  navigate: (workspace: number, request: Navigation) => invoke<Destination>('navigate', { workspace, request }),
  readPreview: (pdfId: number) => invoke<ArrayBuffer>('read_preview', { pdfId }),
  exportPdf: (pdfId: number) => invoke<boolean>('export_pdf', { pdfId }),
  folder: (current: number | null) => invoke<Omit<Project, 'main'> | null>('open_project', { current }),
  openEntry: (projectId: number, entry: number) =>
    invoke<OpenedDocument>('open_project_file', { projectId, entry }),
  setMain: (projectId: number, id: number) => invoke<number>('set_main_document', { projectId, id }),
  closeProject: (projectId: number) => invoke<void>('close_project', { projectId }),
  open: (current: number | null) => invoke<OpenedDocument | null>('open_document', { current }),
  example: () => invoke<OpenedDocument>('open_example'),
  reload: (id: number) => invoke<OpenedDocument>('reload_document', { id }),
  save: (id: number, revision: number, text: string) =>
    invoke<number>('save_document', { id, revision, text }),
  close: (id: number) => invoke<void>('close_document', { id }),
  saveRecoveryDraft: (id: number, revision: number, text: string) =>
    invoke<void>('save_recovery_draft', { id, revision, text }),
  listRecovery: () => invoke<RecoveryDraft[]>('list_recovery_drafts'),
  restoreRecovery: (current: number | null, ids: string[]) =>
    invoke<RestoredWorkspace>('restore_recovery', { current, ids }),
  discardRecovery: (ids: string[]) => invoke<void>('discard_recovery', { ids }),
  exportRecovery: (id: string) => invoke<boolean>('export_recovery_draft', { id }),
  quit: () => getCurrentWindow().destroy(),
  onQuit: async (request: () => void) => {
    if (!isTauri()) throw new Error('Open TeXCraft Studio in the desktop app to work with local files.')
    return getCurrentWindow().onCloseRequested(event => {
      event.preventDefault()
      request()
    })
  },
}
