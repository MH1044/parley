//! Two-voice dialogues in the app service (docs/modules/23-two-voice-dialogues.md):
//! `lesson_start(.., "dialogue")` and `dialogue_say`.
//!
//! A dialogue is course content played offline: no client is asked for, nothing is sent, and no
//! card is reviewed. It runs as a story does (kind `story`, its choices graded as `q1` and `q2`),
//! under the skill id `<unit id>.dialogue` so the unit's story counts are untouched.

use super::audio::{cannot_play, checked_text, no_voice, spoken_by_os};
use super::story::StoryRun;
use super::{Parley, open_store, session_id};
use crate::ai::{StoryQuestion, per_language};
use crate::api::{LessonStarted, TtsPlayed};
use crate::audio::{dialogue_voice, voices_for};
use crate::content::dialogues::is_learner_line;
use crate::content::{DialogueLine, DialogueView, ReviewStatus, Spoken};
use crate::env::{Rng, local_date};
use crate::error::{AppError, ErrorCode};
use crate::exercise::Origin;
use crate::game::SessionKind;
use crate::store::SessionStart;

/// "This unit has no dialogue." (module 23)
fn no_dialogue() -> AppError {
    AppError::new(ErrorCode::NotFound, "This unit has no dialogue.")
}

/// The right line placed among its wrong lines at a drawn position, and that position.
fn drawn_options(right: Spoken, wrong: &[Spoken], rng: &mut dyn Rng) -> (Vec<Spoken>, u32) {
    let at = (rng.next_u64() % (wrong.len() as u64 + 1)) as usize;
    let mut options: Vec<Spoken> = wrong.to_vec();
    options.insert(at, right);
    (options, at as u32)
}

impl Parley {
    /// `lesson_start(.., "dialogue")`: the dialogue of the unit whose last skill is `skill_id`.
    /// The options of each of the learner's turns come in a drawn order, with nothing marking the
    /// right one; the run holds which it is.
    pub(crate) fn dialogue_start(&mut self, skill_id: &str) -> Result<LessonStarted, AppError> {
        let (lang, course) = self.skill_course(skill_id)?;
        let unit = course
            .syllabus
            .units
            .iter()
            .find(|unit| unit.skills.last().is_some_and(|last| last.id == skill_id))
            .ok_or_else(no_dialogue)?;
        let dialogue = course
            .dialogues
            .as_ref()
            .and_then(|all| all.dialogues.iter().find(|d| d.unit == unit.id))
            .ok_or_else(no_dialogue)?;
        let mut lines = Vec::new();
        let mut questions = Vec::new();
        for (i, line) in dialogue.lines.iter().enumerate() {
            if is_learner_line(i) {
                let right = Spoken {
                    target: line.target.clone(),
                    en: line.en.clone(),
                };
                let (options, answer) = drawn_options(right, &line.wrong, &mut *self.env.rng);
                questions.push(StoryQuestion {
                    question_en: String::new(),
                    options: options.iter().map(|o| o.target.clone()).collect(),
                    answer_index: answer,
                    paragraph: 0,
                });
                lines.push(DialogueLine::You { options });
            } else {
                lines.push(DialogueLine::Partner {
                    target: line.target.clone(),
                    en: line.en.clone(),
                });
            }
        }
        let view = DialogueView {
            title: dialogue.title.clone(),
            title_en: dialogue.title_en.clone(),
            setting_en: dialogue.setting_en.clone(),
            partner: dialogue.partner.clone(),
            beta: dialogue.status == ReviewStatus::Unreviewed,
            lines,
        };
        let run_skill = format!("{}.dialogue", unit.id);
        let voice = !voices_for(&self.audio.os.list(), lang).is_empty();
        let store = open_store(&mut self.store)?;
        let clock = &*self.env.clock;
        let id = session_id("s", &mut *self.env.rng);
        let date = local_date(clock);
        store.start_session(
            &SessionStart {
                id: &id,
                lang,
                kind: SessionKind::Story,
                skill_id: Some(&run_skill),
                started_at: clock.now_ms(),
                local_date: date,
            },
            None,
        )?;
        let count = questions.len();
        self.story_runs.insert(
            id.clone(),
            StoryRun {
                local_date: date,
                questions,
                answered: vec![None; count],
                dialogue: true,
            },
        );
        Ok(LessonStarted {
            session_id: id,
            kind: "dialogue".into(),
            skill_id: Some(skill_id.to_string()),
            origin: Origin::Template,
            exercises: Vec::new(),
            attributions: Vec::new(),
            notice: None,
            ai_error: None,
            story: None,
            reading: None,
            dialogue: Some(view),
            form_cards: Vec::new(),
            voice,
            skill_title: None,
        })
    }

    /// `dialogue_say`: reads `text` for one person of a dialogue with an OS voice of `lang`, never
    /// a natural one (a dialogue makes no request). `speaker` 0 is the partner, anything else the
    /// learner; one installed voice reads both, the learner's at a slower rate. No voice is the
    /// `no_voice` error `tts_play` gives.
    pub fn dialogue_say(
        &mut self,
        text: &str,
        lang: &str,
        speaker: u8,
    ) -> Result<TtsPlayed, AppError> {
        let lang = self.lang(lang)?;
        let text = checked_text(text)?;
        let installed = self.audio.os.list();
        let chosen = per_language(&self.settings.audio.os_voice, lang).map(str::to_string);
        let Some((voice, rate)) = dialogue_voice(
            &installed,
            lang,
            chosen.as_deref(),
            self.audio.os.rates(),
            speaker.min(1),
        ) else {
            return Err(no_voice(lang));
        };
        // One sound at a time: a clip still playing stops before the voice starts.
        self.audio.player.stop();
        self.audio
            .os
            .speak(text, &voice, rate)
            .map_err(|_| cannot_play())?;
        Ok(spoken_by_os())
    }
}
