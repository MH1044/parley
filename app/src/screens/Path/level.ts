import type { PathSkill, PathView } from '../../api/commands'

/** The level after each CEFR level, for "34% of the way to A2". */
const NEXT: Record<string, string> = { A1: 'A2', A2: 'B1', B1: 'B2', B2: 'C1', C1: 'C2' }

/** A skill counts as done when it is practised or mastered, or the placement test passed it. */
export function skillDone(skill: PathSkill): boolean {
  return skill.state === 'practised' || skill.state === 'mastered' || skill.tested_out
}

/**
 * The learner's level on the path (Top 25 #19 of the test report): the CEFR level of the first
 * unit with a skill not yet done, and the share of that level's skills done, rounded down; with
 * every skill done, the course's last level at 100%. Null for a path with no skills or a level
 * with no next one.
 */
export function levelOf(path: PathView): { level: string; percent: number; next: string } | null {
  const skills = path.units.flatMap((unit) => unit.skills.map((skill) => ({ skill, cefr: unit.cefr })))
  if (skills.length === 0) return null
  const current = skills.find(({ skill }) => !skillDone(skill))?.cefr ?? skills[skills.length - 1].cefr
  const atLevel = skills.filter(({ cefr }) => cefr === current)
  const done = atLevel.filter(({ skill }) => skillDone(skill)).length
  const next = NEXT[current]
  if (!next) return null
  return { level: current, percent: Math.floor((done * 100) / atLevel.length), next }
}
