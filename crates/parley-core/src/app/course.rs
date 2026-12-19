//! Courses and the path: `course_list`, `course_start`, `path_get` and `skill_get`.

use super::audio::has_voice;
use super::{Course, Parley, no_such_skill, not_started, open_store};
use crate::api::{
    CourseSummary, NextUp, PathSkill, PathStory, PathUnit, PathView, SkillDetail, StoryNext,
    WeekDay, Word, language_name,
};
use crate::content::{ItemKind, Lang};
use crate::env::{LocalDate, local_date};
use crate::error::AppError;
use crate::game::{DayRow, lessons_about, minutes_for, streak};
use crate::settings::Settings;
use crate::srs::mastery::first_unmet_prerequisite;
use crate::srs::{SkillState, skill_mastery, skill_state};
use crate::store::{CourseRow, Store, StoreError};

/// One course as the language list shows it.
pub(crate) fn summary(
    lang: Lang,
    course: &Course,
    row: Option<CourseRow>,
    active: Option<&str>,
) -> CourseSummary {
    CourseSummary {
        lang: lang.as_str().to_string(),
        name: language_name(lang).to_string(),
        started: row.is_some(),
        active: active == Some(lang.as_str()),
        placement_done: row.as_ref().is_some_and(|r| r.placement_index.is_some()),
        cefr_estimate: row.and_then(|r| r.cefr_estimate),
        skills: course.syllabus.skills().count(),
    }
}

/// The skill's state and mastery now; a skill the store does not know is locked.
fn progress(store: &Store, skill_id: &str, now: i64) -> Result<(SkillState, f64), StoreError> {
    match skill_state(store, skill_id, now) {
        Ok(state) => Ok((state, skill_mastery(store, skill_id, now)?)),
        Err(StoreError::UnknownSkill(_)) => Ok((SkillState::Locked, 0.0)),
        Err(e) => Err(e),
    }
}

/// A skill's next lesson (module 15): its number (1 + the finished lessons), about how many
/// lessons the skill takes in all, and about how many minutes a lesson takes.
fn next_lesson(
    store: &Store,
    skill_id: &str,
    settings: &Settings,
) -> Result<(u32, u32, u32), StoreError> {
    let progress = store.lesson_progress(skill_id)?;
    Ok((
        progress.finished + 1,
        lessons_about(
            progress.items,
            progress.introduced,
            settings.new_items_per_lesson,
            progress.finished,
        ),
        minutes_for(settings.lesson_length),
    ))
}

/// This week, Monday to Sunday, from the daily rows: a day is active when a session was finished
/// on it, frozen when a freeze kept it, and to come when it is after today.
fn week_of(daily: &[DayRow], today: LocalDate) -> Vec<WeekDay> {
    // 1970-01-01 was a Thursday: Monday is weekday 0.
    let monday = today.days() - (today.days() + 3).rem_euclid(7);
    (0..7)
        .map(|offset| {
            let date = LocalDate::from_days(monday + offset);
            let row = daily.iter().find(|row| row.local_date == date);
            WeekDay {
                local_date: date,
                active: row.is_some_and(|row| row.sessions > 0),
                frozen: row.is_some_and(|row| row.frozen),
                future: date > today,
            }
        })
        .collect()
}

impl Parley {
    /// Every bundled course, in the order es, fr, de.
    pub fn course_list(&mut self) -> Result<Vec<CourseSummary>, AppError> {
        let store = open_store(&mut self.store)?;
        let active = self.settings.active_course.as_deref();
        let mut list = Vec::new();
        for (lang, course) in &self.content {
            list.push(summary(*lang, course, store.course(*lang)?, active));
        }
        Ok(list)
    }

    /// Starts (or brings up to date) a course from the bundled syllabus and makes it the
    /// active course.
    pub fn course_start(&mut self, lang: &str) -> Result<CourseSummary, AppError> {
        let lang = self.lang(lang)?;
        let now = self.env.clock.now_ms();
        let store = open_store(&mut self.store)?;
        let course = &self.content[&lang];
        store.start_course(&course.syllabus, &course.forms, now)?;
        let row = store.course(lang)?;
        let mut settings = self.settings.clone();
        settings.active_course = Some(lang.as_str().to_string());
        self.save_settings(settings)?;
        Ok(summary(
            lang,
            &self.content[&lang],
            row,
            Some(lang.as_str()),
        ))
    }

    /// The path of a started course: its units in syllabus order with each skill's state and
    /// mastery, the skill Continue opens (the first available or learning one), the due count,
    /// the streak and today's XP.
    pub fn path_get(&mut self, lang: &str) -> Result<PathView, AppError> {
        let lang = self.lang(lang)?;
        let store = open_store(&mut self.store)?;
        if store.course(lang)?.is_none() {
            return Err(not_started());
        }
        let clock = &*self.env.clock;
        let now = clock.now_ms();
        let course = &self.content[&lang];
        let mut units = Vec::new();
        let mut next_skill_id = None;
        let mut next = None;
        let mut story_next = None;
        for (index, unit) in course.syllabus.units.iter().enumerate() {
            let mut skills = Vec::new();
            for skill in &unit.skills {
                let (state, mastery) = progress(store, &skill.id, now)?;
                let tested_out = match store.skill_info(&skill.id) {
                    Ok(info) => info.tested_out,
                    Err(StoreError::UnknownSkill(_)) => false,
                    Err(e) => return Err(e.into()),
                };
                if next_skill_id.is_none()
                    && matches!(state, SkillState::Available | SkillState::Learning)
                {
                    next_skill_id = Some(skill.id.clone());
                    let (lesson_n, lessons_about, minutes) =
                        next_lesson(store, &skill.id, &self.settings)?;
                    next = Some(NextUp {
                        skill_id: skill.id.clone(),
                        skill_title: skill.title.clone(),
                        unit_n: index + 1,
                        lesson_n,
                        lessons_about,
                        first_lesson: lesson_n == 1,
                        minutes,
                    });
                }
                skills.push(PathSkill {
                    id: skill.id.clone(),
                    title: skill.title.clone(),
                    can_do: skill.can_do.clone(),
                    cefr: skill.cefr,
                    state,
                    mastery,
                    tested_out,
                });
            }
            // The Story node ends the unit while stories are on; it opens once the unit's last
            // skill is practised (module 07).
            let story = skills
                .last()
                .filter(|_| self.settings.ai.stories)
                .map(|last| PathStory {
                    skill_id: last.id.clone(),
                    available: matches!(last.state, SkillState::Practised | SkillState::Mastered),
                });
            let written = course
                .stories
                .as_ref()
                .and_then(|stories| stories.stories.iter().find(|s| s.unit == unit.id));
            let written_story = written.and(skills.last()).map(|last| PathStory {
                skill_id: last.id.clone(),
                available: last.tested_out
                    || matches!(last.state, SkillState::Practised | SkillState::Mastered),
            });
            // A unit finished through its lessons (not tested out) whose written story has not
            // been opened, before the unit of the next skill.
            if story_next.is_none()
                && next.is_none()
                && let (Some(_), Some(last)) = (&written_story, skills.last())
                && !last.tested_out
                && matches!(last.state, SkillState::Practised | SkillState::Mastered)
                && store.story_sessions(&unit.id)? == 0
            {
                story_next = Some(StoryNext {
                    skill_id: last.id.clone(),
                    unit_n: index + 1,
                    unit_title: unit.title.clone(),
                });
            }
            // The unit's two-voice dialogue opens under the written story's rule (module 23).
            let has_dialogue = course
                .dialogues
                .as_ref()
                .is_some_and(|all| all.dialogues.iter().any(|d| d.unit == unit.id));
            let dialogue = skills
                .last()
                .filter(|_| has_dialogue)
                .map(|last| PathStory {
                    skill_id: last.id.clone(),
                    available: last.tested_out
                        || matches!(last.state, SkillState::Practised | SkillState::Mastered),
                });
            units.push(PathUnit {
                id: unit.id.clone(),
                n: index + 1,
                title: unit.title.clone(),
                cefr: unit.cefr,
                skills,
                story,
                banner: written.map(|story| story.banner_en.clone()),
                written_story,
                dialogue,
            });
        }
        let today = local_date(clock);
        let daily = store.daily()?;
        let state = streak(&daily, today);
        let today_xp = daily
            .iter()
            .find(|row| row.local_date == today)
            .map_or(0, |row| row.xp);
        Ok(PathView {
            lang: lang.as_str().to_string(),
            units,
            next_skill_id,
            next,
            story_next,
            due: store.due_count(lang, now)?,
            streak: state.length,
            freezes: state.freezes,
            today_xp,
            goal_xp: self.settings.daily_goal_xp,
            week: week_of(&daily, today),
            voice: has_voice(&self.audio, &self.settings, lang),
        })
    }

    /// A skill's detail: its can-do statement, grammar note, words, state and, when locked, the
    /// skill that opens it.
    pub fn skill_get(&mut self, skill_id: &str) -> Result<SkillDetail, AppError> {
        let store = open_store(&mut self.store)?;
        let info = match store.skill_info(skill_id) {
            Ok(info) => info,
            Err(StoreError::UnknownSkill(_)) => return Err(no_such_skill()),
            Err(e) => return Err(e.into()),
        };
        let course = info
            .lang
            .parse::<Lang>()
            .ok()
            .and_then(|lang| self.content.get(&lang))
            .ok_or_else(no_such_skill)?;
        let (unit, skill) = course
            .syllabus
            .skills()
            .find(|(_, skill)| skill.id == skill_id)
            .ok_or_else(no_such_skill)?;
        let now = self.env.clock.now_ms();
        let (state, mastery) = progress(store, skill_id, now)?;
        let opened_by = if state == SkillState::Locked {
            first_unmet_prerequisite(store, skill_id)?.map(|id| {
                course
                    .syllabus
                    .skills()
                    .find(|(_, s)| s.id == id)
                    .map_or(id, |(_, s)| s.title.clone())
            })
        } else {
            None
        };
        let words = course
            .items
            .iter()
            .filter(|item| item.skill == skill_id && item.kind == ItemKind::Vocab)
            .map(|item| Word {
                target: item.target.clone(),
                en: item.en.first().cloned().unwrap_or_default(),
            })
            .collect();
        let (lesson_n, lessons_about, minutes) = next_lesson(store, skill_id, &self.settings)?;
        Ok(SkillDetail {
            id: skill.id.clone(),
            title: skill.title.clone(),
            can_do: skill.can_do.clone(),
            cefr: skill.cefr,
            grammar_note: skill.grammar_note.clone(),
            unit_title: unit.title.clone(),
            state,
            mastery,
            words,
            opened_by,
            lesson_n,
            lessons_about,
            minutes,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::parley;
    use crate::error::ErrorCode;
    use crate::srs::SkillState;

    #[test]
    fn a_started_course_has_its_path() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = parley(dir.path());
        let list = app.course_list().unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!((list[0].name.as_str(), list[0].started), ("Spanish", false));
        assert_eq!(
            app.path_get("es").unwrap_err().message,
            "This course has not been started."
        );
        let started = app.course_start("es").unwrap();
        assert!(started.started && started.active && !started.placement_done);
        let path = app.path_get("es").unwrap();
        assert_eq!(path.units.len(), 1);
        assert_eq!(path.units[0].n, 1);
        assert_eq!(path.units[0].skills[0].state, SkillState::Available);
        assert_eq!(path.next_skill_id.as_deref(), Some("es.a1.u01.s01"));
        let next = path.next.as_ref().expect("a new course has a next skill");
        assert_eq!(
            (next.unit_n, next.lesson_n, next.first_lesson, next.minutes),
            (1, 1, true, 2)
        );
        assert_eq!(
            (path.due, path.streak, path.today_xp, path.goal_xp),
            (0, 0, 0, 20)
        );
        let detail = app.skill_get("es.a1.u01.s01").unwrap();
        assert_eq!(detail.words[0].target, "hola");
        assert_eq!(detail.opened_by, None);
        assert_eq!((detail.lesson_n, detail.minutes), (1, 2));
        let err = app.skill_get("es.a1.u09.s09").unwrap_err();
        assert_eq!(
            (err.code, err.message.as_str()),
            (ErrorCode::NotFound, "This skill is not in the course.")
        );
        assert_eq!(
            app.path_get("de").unwrap_err().message,
            "Unknown value de for lang.",
            "a language the app does not ship"
        );
    }
}
