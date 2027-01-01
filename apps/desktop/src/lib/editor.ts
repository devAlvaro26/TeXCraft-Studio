import { Compartment, EditorState, type Text } from '@codemirror/state'
import { EditorView, highlightActiveLine, highlightActiveLineGutter, keymap,
  lineNumbers, drawSelection, highlightSpecialChars } from '@codemirror/view'
import { defaultKeymap, history, historyKeymap } from '@codemirror/commands'
import { bracketMatching, HighlightStyle, StreamLanguage, syntaxHighlighting } from '@codemirror/language'
import { search, searchKeymap, highlightSelectionMatches } from '@codemirror/search'
import { stex } from '@codemirror/legacy-modes/mode/stex'
import { tags } from '@lezer/highlight'

const tex = StreamLanguage.define(stex)
const highlights = HighlightStyle.define([
  { tag: [tags.tagName, tags.keyword], color: 'var(--command)' },
  { tag: [tags.atom, tags.string, tags.bool], color: 'var(--accent)' },
  { tag: [tags.special(tags.variableName), tags.number], color: 'var(--math)' },
  { tag: tags.comment, color: 'var(--muted)', fontStyle: 'italic' },
  { tag: tags.invalid, color: 'var(--danger)' },
])

export type SourceLanguage = 'BibTeX' | 'LaTeX'

export function createEditor(parent: HTMLElement, text: string, language: SourceLanguage, wrap: Compartment,
  onUpdate: (view: EditorView, changed: boolean) => void) {
  return new EditorView({
    parent,
    state: EditorState.create({
      doc: text,
      extensions: [
        lineNumbers(), highlightActiveLineGutter(), highlightActiveLine(),
        highlightSpecialChars(), drawSelection(), history(), bracketMatching(),
        search({ top: true }), highlightSelectionMatches(), tex, syntaxHighlighting(highlights),
        keymap.of([...historyKeymap, ...searchKeymap, ...defaultKeymap]),
        EditorState.tabSize.of(2),
        EditorView.contentAttributes.of({ 'aria-label': language + ' source', spellcheck: 'false' }),
        wrap.of(EditorView.lineWrapping),
        EditorView.updateListener.of(update => {
          if (update.docChanged || update.selectionSet) onUpdate(update.view, update.docChanged)
        }),
      ],
    }),
  })
}

export interface Heading {
  title: string
  level: number
  line: number
}

// Match single-line section and entry headers without expanding TeX or reading other files.
export function outline(doc: Text, language: SourceLanguage): Heading[] {
  const items: Heading[] = []
  let line = 0
  for (const text of doc.iterLines()) {
    line++
    if (language === 'BibTeX') {
      const entry = /^\s*@([a-z]+)\s*[{(]\s*([^\s,{}()=]+)\s*,/i.exec(text)
      if (entry && !/^(comment|preamble|string)$/i.test(entry[1])) {
        items.push({ title: entry[2], line, level: 0 })
      }
      continue
    }
    const match = /^\s*\\(chapter|section|subsection|subsubsection)\*?(?:\[[^\]]*\])?\{([^{}]+)\}/.exec(text)
    if (!match) continue
    const level = ['chapter', 'section', 'subsection', 'subsubsection'].indexOf(match[1])
    items.push({ title: match[2], line, level })
  }
  const base = items.reduce((min, item) => Math.min(min, item.level), 3)
  for (const item of items) item.level -= base
  return items
}
