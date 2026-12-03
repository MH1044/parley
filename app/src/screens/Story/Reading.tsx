import { useRef, useState, type KeyboardEvent } from 'react'
import type { Span } from '../../api/commands'
import { t } from '../../strings'

interface ParagraphProps {
  spans: Span[]
  english: string
  lang: string
}

/** What a word's popover says: its English, its citation form, a name, or its digits. */
function glossOf(span: Span): string {
  switch (span.kind) {
    case 'word':
      return span.lemma
        ? t('reading.word_lemma', { surface: span.surface, lemma: span.lemma, meaning: span.en })
        : t('reading.word', { surface: span.surface, meaning: span.en })
    case 'name':
      return t('reading.name', { surface: span.surface })
    case 'number':
      return t('reading.word', { surface: span.surface, meaning: span.digits ?? span.surface })
    default:
      return ''
  }
}

/**
 * One paragraph of a written story (module 19): every word is a button that shows its English in
 * a popover. The paragraph is one tab stop; the arrow keys move between its words, Enter or a
 * click shows the word's English, and Esc closes it. **Show in English** shows the paragraph's
 * English under it.
 */
export function ReadingParagraph({ spans, english, lang }: ParagraphProps) {
  const words = spans
    .map((span, index) => ({ span, index }))
    .filter(({ span }) => span.kind !== 'text')
  const [focus, setFocus] = useState(0)
  const [open, setOpen] = useState<number | null>(null)
  const [showEnglish, setShowEnglish] = useState(false)
  const buttons = useRef<(HTMLButtonElement | null)[]>([])

  function move(to: number) {
    const next = Math.max(0, Math.min(words.length - 1, to))
    setFocus(next)
    setOpen(null)
    buttons.current[next]?.focus()
  }

  function onKey(event: KeyboardEvent<HTMLButtonElement>, position: number) {
    if (event.key === 'ArrowRight' || event.key === 'ArrowDown') {
      event.preventDefault()
      move(position + 1)
    } else if (event.key === 'ArrowLeft' || event.key === 'ArrowUp') {
      event.preventDefault()
      move(position - 1)
    } else if (event.key === 'Home') {
      event.preventDefault()
      move(0)
    } else if (event.key === 'End') {
      event.preventDefault()
      move(words.length - 1)
    } else if (event.key === 'Escape' && open !== null) {
      // The popover closes first; the screen's own Esc is not reached.
      event.preventDefault()
      event.stopPropagation()
      setOpen(null)
    }
  }

  return (
    <div className="reading-paragraph">
      <p className="paragraph" lang={lang}>
        {spans.map((span, index) => {
          if (span.kind === 'text') return <span key={index}>{span.text}</span>
          const position = words.findIndex((word) => word.index === index)
          return (
            <span key={index} className="word-wrap">
              <button
                type="button"
                className={`word ${span.kind}`}
                tabIndex={position === focus ? 0 : -1}
                aria-expanded={open === position}
                ref={(element) => {
                  buttons.current[position] = element
                }}
                onFocus={() => setFocus(position)}
                onClick={() => setOpen(open === position ? null : position)}
                onKeyDown={(event) => onKey(event, position)}
              >
                {span.surface}
              </button>
              {open === position && (
                <span role="tooltip" className="gloss" lang="en">
                  {glossOf(span)}
                </span>
              )}
            </span>
          )
        })}
      </p>
      <button type="button" className="link" onClick={() => setShowEnglish(!showEnglish)}>
        {showEnglish ? t('reading.hide_english') : t('reading.show_english')}
      </button>
      {showEnglish && (
        <p className="paragraph-en" lang="en">
          {english}
        </p>
      )}
    </div>
  )
}
