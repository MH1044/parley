import { useId } from 'react'
import type { Exercise } from '../../api/commands'
import ListenType from '../../components/ListenType'
import MatchPairs from '../../components/MatchPairs'
import PlayButton from '../../components/PlayButton'
import SpeakExercise, { type SpeakProps } from '../../components/SpeakExercise'
import WordBank from '../../components/WordBank'
import { t } from '../../strings'
import { accentsOf, choosePair, lemmaToForm, meaningOrder, usesWordBank, type Draft } from './draft'

/** What Fill the gap offers on request (module 17); the lesson owns it, so a submit can tell. */
export interface GapHelp {
  /** Show a hint was pressed (a gap with no English sentence). */
  hint: boolean
  /** The first letter, once shown (on request, or after Check on an empty box). */
  letter: string | null
  /** The letter was asked for with its button, so this exercise says "Starts with v" itself. */
  letterAsked: boolean
  onHint: () => void
  onLetter: () => void
}

interface Props {
  exercise: Exercise
  /** The course language's code, for `lang` attributes. */
  lang: string
  /** The course language's English name. */
  language: string
  wordBank: boolean
  draft: Draft
  checked: boolean
  onDraft: (draft: Draft) => void
  /** The session a natural voice's charge is added to (null when there is none). */
  sessionId?: string | null
  /** Read the target-language prompt aloud once when the exercise is shown. */
  autoPlay?: boolean
  /** Can't listen now, on a listening exercise. */
  onCantListen?: () => void
  /** The take, the check and its result of a speaking exercise (module 10). */
  speak?: SpeakProps
  /** The exercise's tiles (`tilesFor`), when it is a typed one (module 17). */
  tiles?: string[] | null
  help?: GapHelp
  /** Type or Tiles chosen: saved and used from then on (module 17). */
  onAnswerWith?: (tiles: boolean) => void
}

interface AccentKeysProps {
  /** The answer box the letters type into, at its cursor. */
  inputId: string
  letters: string[]
  value: string
  disabled: boolean
  onChange: (value: string) => void
}

/**
 * The accent and special letters of the course language under a typed answer, so a learner
 * without them on the keyboard can type "é" or "ß" (added after testing, 2026-12-03). A press
 * types the letter at the box's cursor and leaves the focus in the box.
 */
function AccentKeys({ inputId, letters, value, disabled, onChange }: AccentKeysProps) {
  if (letters.length === 0) return null
  function type(letter: string) {
    const box = document.getElementById(inputId)
    const input = box instanceof HTMLInputElement ? box : null
    const start = input?.selectionStart ?? value.length
    const end = input?.selectionEnd ?? value.length
    onChange(value.slice(0, start) + letter + value.slice(end))
    const caret = start + letter.length
    requestAnimationFrame(() => {
      input?.focus()
      input?.setSelectionRange(caret, caret)
    })
  }
  return (
    <div className="accent-keys" role="group" aria-label={t('accents.label')}>
      {letters.map((letter) => (
        <button
          key={letter}
          type="button"
          className="accent-key"
          tabIndex={-1}
          disabled={disabled}
          onMouseDown={(event) => event.preventDefault()}
          onClick={() => type(letter)}
        >
          {letter}
        </button>
      ))}
    </div>
  )
}

interface AnswerWithProps {
  tiles: boolean
  disabled: boolean
  onChange: (tiles: boolean) => void
}

/** Type or Tiles: a two-button group above a typed answer, the one in use pressed (module 17). */
function AnswerWith({ tiles, disabled, onChange }: AnswerWithProps) {
  return (
    <div className="answer-with" role="group" aria-label={t('answer_with.label')}>
      <button type="button" aria-pressed={!tiles} disabled={disabled} onClick={() => onChange(false)}>
        {t('answer_with.type')}
      </button>
      <button type="button" aria-pressed={tiles} disabled={disabled} onClick={() => onChange(true)}>
        {t('answer_with.tiles')}
      </button>
    </div>
  )
}

interface AnswerBoxProps {
  value: string
  lang: string
  disabled: boolean
  onChange: (value: string) => void
  /** The accent letters under the box: the course language's, none for English. */
  accents?: string[]
}

/** The text box a typed answer goes in. */
function AnswerBox({ value, lang, disabled, onChange, accents = [] }: AnswerBoxProps) {
  const id = useId()
  return (
    <div className="answer">
      <label htmlFor={id}>{t('exercise.answer')}</label>
      <input
        id={id}
        type="text"
        lang={lang}
        value={value}
        disabled={disabled}
        autoComplete="off"
        autoCorrect="off"
        spellCheck={false}
        autoFocus
        onChange={(event) => onChange(event.target.value)}
      />
      <AccentKeys inputId={id} letters={accents} value={value} disabled={disabled} onChange={onChange} />
    </div>
  )
}

/**
 * The instruction, the prompt and the answer input of one exercise. A prompt in the course
 * language has Play and Slow beside it, and a listening exercise hides its sentence: it is heard,
 * not read.
 */
export default function ExerciseView({
  exercise,
  lang,
  language,
  wordBank,
  draft,
  checked,
  onDraft,
  sessionId = null,
  autoPlay = false,
  onCantListen,
  speak,
  tiles = null,
  help,
  onAnswerWith,
}: Props) {
  const bankOn = usesWordBank(exercise, wordBank, tiles)
  const textBox = (answerLang: string) =>
    bankOn ? (
      bank()
    ) : (
      <AnswerBox
        value={draft.text}
        lang={answerLang}
        disabled={checked}
        onChange={(text) => onDraft({ ...draft, text })}
        accents={answerLang === lang ? accentsOf(lang) : []}
      />
    )
  const bank = () => (
    <WordBank
      tiles={tiles ?? (exercise.type === 'translate_to_target' ? (exercise.tiles ?? []) : [])}
      chosen={draft.tiles}
      disabled={checked}
      onChange={(chosen) => onDraft({ ...draft, tiles: chosen })}
    />
  )
  const answerWith =
    tiles && tiles.length > 0 && onAnswerWith ? (
      <AnswerWith tiles={bankOn} disabled={checked} onChange={onAnswerWith} />
    ) : null

  switch (exercise.type) {
    case 'pick_meaning':
      return (
        <div className="exercise">
          <h1>{t('exercise.pick_meaning', { target: exercise.prompt_target })}</h1>
          <PlayButton
            text={exercise.prompt_target}
            lang={lang}
            sessionId={sessionId}
            autoPlay={autoPlay}
          />
          <div role="radiogroup" aria-label={t('exercise.options')} className="options">
            {exercise.options.map((option, index) => (
              <label key={`${exercise.id}-${index}`} className="option">
                <input
                  type="radio"
                  name={`options-${exercise.id}`}
                  value={index}
                  checked={draft.choice === index}
                  disabled={checked}
                  onChange={() => onDraft({ ...draft, choice: index })}
                />
                <span>{option}</span>
              </label>
            ))}
          </div>
        </div>
      )
    case 'translate_to_target':
      return (
        <div className="exercise">
          <h1>{t('exercise.translate_to_target', { language })}</h1>
          <p className="prompt" lang="en">
            {exercise.prompt_en}
          </p>
          {answerWith}
          {textBox(lang)}
        </div>
      )
    case 'translate_to_en':
      return (
        <div className="exercise">
          <h1>{t('exercise.translate_to_en')}</h1>
          <p className="prompt" lang={lang}>
            {exercise.prompt_target}
          </p>
          <PlayButton
            text={exercise.prompt_target}
            lang={lang}
            sessionId={sessionId}
            autoPlay={autoPlay}
          />
          {answerWith}
          {textBox('en')}
        </div>
      )
    case 'fill_gap':
      return (
        <div className="exercise">
          <h1>{t('exercise.fill_gap')}</h1>
          <p className="prompt" lang={lang}>
            {exercise.sentence}
          </p>
          {exercise.sentence_en && (
            <p className="prompt" lang="en">
              {t('exercise.in_english', { sentence: exercise.sentence_en })}
            </p>
          )}
          {/* The word to put in the right form, when the gap wants another form of it. */}
          {lemmaToForm(exercise.item_id, exercise.answer) && (
            <p className="hint">
              <span lang={lang}>({lemmaToForm(exercise.item_id, exercise.answer)})</span>
            </p>
          )}
          {!exercise.sentence_en && help?.hint && (
            <p className="hint">
              <span className="label">{t('exercise.hint')}</span> <span lang="en">{exercise.hint_en}</span>
            </p>
          )}
          {help?.letterAsked && help.letter && (
            <p role="status" className="hint">
              {t('exercise.first_letter', { letter: help.letter })}
            </p>
          )}
          {help && !checked && (
            <button
              type="button"
              disabled={help.letter !== null && (!!exercise.sentence_en || help.hint)}
              onClick={!exercise.sentence_en && !help.hint ? help.onHint : help.onLetter}
            >
              {!exercise.sentence_en && !help.hint ? t('exercise.show_hint') : t('exercise.show_letter')}
            </button>
          )}
          {answerWith}
          {textBox(lang)}
        </div>
      )
    case 'listen_type':
      return (
        <ListenType
          text={exercise.text}
          lang={lang}
          sessionId={sessionId}
          autoPlay={autoPlay}
          value={draft.text}
          checked={checked}
          onChange={(text) => onDraft({ ...draft, text })}
          onCantListen={() => onCantListen?.()}
          answerWith={answerWith}
          bank={bankOn ? bank() : undefined}
          accents={(inputId) => (
            <AccentKeys
              inputId={inputId}
              letters={accentsOf(lang)}
              value={draft.text}
              disabled={checked}
              onChange={(text) => onDraft({ ...draft, text })}
            />
          )}
        />
      )
    case 'speak':
      return speak ? (
        <SpeakExercise
          text={exercise.text}
          promptEn={exercise.prompt_en}
          lang={lang}
          sessionId={sessionId}
          autoPlay={autoPlay}
          {...speak}
        />
      ) : (
        <div className="exercise">
          <h1>{t('exercise.speak')}</h1>
          <p className="prompt" lang={lang}>
            {exercise.text}
          </p>
          {textBox(lang)}
        </div>
      )
    case 'match_pairs':
      return (
        <div className="exercise">
          <h1>{t('exercise.match_pairs')}</h1>
          <MatchPairs
            pairs={exercise.pairs}
            rows={meaningOrder(exercise.pairs.length, exercise.english_order)}
            matched={draft.pairs}
            half={draft.half}
            disabled={checked}
            checked={checked}
            onChoose={(choice) => onDraft(choosePair(draft, choice))}
            onStartOver={() => onDraft({ ...draft, pairs: [], half: null })}
          />
        </div>
      )
  }
}
