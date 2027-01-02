import type { CompletionResult } from '@codemirror/autocomplete'
import { Compartment, StateEffect, type Text } from '@codemirror/state'
import { EditorView } from '@codemirror/view'
import { undo, redo, undoDepth, redoDepth } from '@codemirror/commands'
import { openSearchPanel } from '@codemirror/search'
import { untrack } from 'svelte'
import { createEditor, outline, type Heading, type SourceLanguage } from './editor'
import type { OpenedDocument, Failure } from './desktop'

// Each mounted tab owns one editor, including its undo stack, selection, and scroll position.
export class DocumentTab {
  readonly file: OpenedDocument
  readonly language: SourceLanguage
  dirty = $state(false)
  saving = $state(false)
  error: Failure | null = $state(null)
  recoveryConflict?: Failure
  wrap = $state(true)
  canUndo = $state(false)
  canRedo = $state(false)
  line = $state(1)
  column = $state(1)
  entries: Heading[] = $state.raw([])
  current = $derived(this.entries.filter(entry => entry.line <= this.line).at(-1)?.line)
  private view!: EditorView
  private saved!: Text
  private timer?: ReturnType<typeof setTimeout>
  private draftTimer?: ReturnType<typeof setTimeout>
  private suggestions?: CompletionResult
  private completionReady = false
  private wrapping = new Compartment()

  constructor(
    file: OpenedDocument,
    private edited: () => void,
    private onDraft?: (tab: DocumentTab) => void,
    private recovered?: string,
  ) {
    this.file = file
    this.language = /\.bib$/i.test(file.name) ? 'BibTeX' : 'LaTeX'
  }

  mount = (parent: HTMLElement) => {
    this.view = createEditor(parent, this.file.text, this.language, this.wrapping, (view, changed) => {
      const { state } = view
      const head = state.selection.main.head
      const row = state.doc.lineAt(head)
      this.line = row.number
      this.column = head - row.from + 1
      this.canUndo = undoDepth(state) > 0
      this.canRedo = redoDepth(state) > 0
      if (changed) {
        this.suggestions = undefined
        this.edited()
        this.dirty = !state.doc.eq(this.saved)
        clearTimeout(this.timer)
        this.timer = setTimeout(() => { this.entries = outline(state.doc, this.language) }, 200)
        this.scheduleDraft()
      }
    })
    this.saved = this.view.state.doc
    if (this.recovered !== undefined && this.recovered !== this.file.text) {
      // The edit callback reads build state. Tracking it in the attachment would
      // remount the editor and lose the restored buffer when a build starts.
      const insert = this.recovered
      untrack(() => this.view.dispatch({ changes: { from: 0, to: this.view.state.doc.length, insert } }))
      clearTimeout(this.draftTimer)
      this.recovered = undefined
    }
    this.entries = outline(this.view.state.doc, this.language)
    return () => {
      clearTimeout(this.timer)
      clearTimeout(this.draftTimer)
      this.view.destroy()
    }
  }

  snapshot() { return this.view.state.doc }
  scheduleDraft() {
    clearTimeout(this.draftTimer)
    if (this.onDraft) this.draftTimer = setTimeout(() => this.onDraft?.(this), 1200)
  }
  acknowledge(snapshot: Text) {
    clearTimeout(this.draftTimer)
    this.recoveryConflict = undefined
    this.saved = snapshot
    this.dirty = !this.view.state.doc.eq(snapshot)
    if (this.dirty) this.scheduleDraft()
  }
  focus() { this.view.focus() }
  hasFocus() { return this.view.hasFocus }
  measure() { this.view.requestMeasure() }
  find() { openSearchPanel(this.view) }
  undo() { undo(this.view); this.focus() }
  redo() { redo(this.view); this.focus() }

  goTo(entry: Heading) {
    this.goToLine(entry.line)
  }

  labelRange() {
    const { doc, selection } = this.view.state
    const { head, empty } = selection.main
    if (!empty) return
    const row = doc.lineAt(head)
    const prefix = doc.sliceString(row.from, head).match(/\\(?:ref|eqref|pageref|autoref|[cC]ref|nameref)\*?\{([^{}\s,]*)$/)
    if (!prefix) return
    const suffix = doc.sliceString(head, row.to).match(/^[^{}\s,]*/)?.[0] ?? ''
    return { from: head - prefix[1].length, to: head + suffix.length }
  }

  async suggest(labels: string[], valid: () => boolean) {
    const { autocompletion, startCompletion } = await import('@codemirror/autocomplete')
    if (!valid()) return
    if (!this.completionReady) {
      this.view.dispatch({ effects: StateEffect.appendConfig.of(autocompletion({
        activateOnTyping: false,
        override: [() => this.suggestions ?? null],
      })) })
      this.completionReady = true
    }
    const range = this.labelRange()
    if (!range) return
    this.suggestions = { ...range, options: labels.map(label => ({ label, type: 'reference' })) }
    this.focus()
    startCompletion(this.view)
  }

  goToLine(line: number, character = 0) {
    if (!Number.isInteger(line) || line < 1 || line > this.view.state.doc.lines) return false
    const row = this.view.state.doc.line(line)
    if (!Number.isInteger(character) || character < 0 || character > row.length) return false
    if (/[\uDC00-\uDFFF]/.test(row.text.charAt(character))) return false
    const from = row.from + character
    this.view.dispatch({ selection: { anchor: from }, effects: EditorView.scrollIntoView(from, { y: 'center' }) })
    this.focus()
    return true
  }

  toggleWrap() {
    this.wrap = !this.wrap
    this.view.dispatch({ effects: this.wrapping.reconfigure(this.wrap ? EditorView.lineWrapping : []) })
    this.focus()
  }
}
