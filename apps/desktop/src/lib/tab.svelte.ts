import { Compartment, type Text } from '@codemirror/state'
import { EditorView } from '@codemirror/view'
import { undo, redo, undoDepth, redoDepth } from '@codemirror/commands'
import { openSearchPanel } from '@codemirror/search'
import { createEditor, outline, type Heading } from './editor'
import type { OpenedDocument, Failure } from './desktop'

// Each mounted tab owns one editor, including its undo stack, selection, and scroll position.
export class DocumentTab {
  readonly file: OpenedDocument
  dirty = $state(false)
  saving = $state(false)
  error: Failure | null = $state(null)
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
  private wrapping = new Compartment()

  constructor(file: OpenedDocument, private edited: () => void) {
    this.file = file
  }

  mount = (parent: HTMLElement) => {
    this.view = createEditor(parent, this.file.text, this.wrapping, (view, changed) => {
      const { state } = view
      const head = state.selection.main.head
      const row = state.doc.lineAt(head)
      this.line = row.number
      this.column = head - row.from + 1
      this.canUndo = undoDepth(state) > 0
      this.canRedo = redoDepth(state) > 0
      if (changed) {
        this.edited()
        this.dirty = !state.doc.eq(this.saved)
        clearTimeout(this.timer)
        this.timer = setTimeout(() => { this.entries = outline(state.doc) }, 200)
      }
    })
    this.saved = this.view.state.doc
    this.entries = outline(this.saved)
    return () => {
      clearTimeout(this.timer)
      this.view.destroy()
    }
  }

  snapshot() { return this.view.state.doc }
  acknowledge(snapshot: Text) {
    this.saved = snapshot
    this.dirty = !this.view.state.doc.eq(snapshot)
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

  goToLine(line: number) {
    if (!Number.isInteger(line) || line < 1 || line > this.view.state.doc.lines) return false
    const { from } = this.view.state.doc.line(line)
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
