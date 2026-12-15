//! How far along a skill is, for the path's Next card, the skill page and the lesson end
//! (docs/modules/15-lesson-flow.md, Design notes).

use std::collections::HashSet;

use crate::exercise::compose::{ComposeRequest, compose};
use crate::srs::{SkillState, mastered_if_right, skill_state};
use crate::store::{Store, StoreError};

/// "1 more lesson to master {skill}." (module 15, Design notes): the skill is not mastered at
/// `now_ms`, and the plan of its next lesson, composed from the store as a lesson start would
/// compose it, would make it mastered if every planned answer were right. A guess is never shown
/// as a promise: anything else is false.
pub fn one_more_to_master(
    store: &Store,
    request: &ComposeRequest,
    now_ms: i64,
) -> Result<bool, StoreError> {
    if skill_state(store, &request.skill_id, now_ms)? == SkillState::Mastered {
        return Ok(false);
    }
    let plan = compose(request, store, now_ms)?;
    let planned: HashSet<_> = plan
        .entries
        .iter()
        .map(|entry| (entry.item_id.clone(), entry.facet))
        .collect();
    mastered_if_right(store, &request.skill_id, &planned, now_ms)
}

/// About how many lessons the skill takes in all: the lessons already finished, plus one for each
/// `new_per_lesson` items still to introduce (at least one more). It only changes as items are
/// introduced, so it never moves backwards within a skill except when the setting changes.
pub fn lessons_about(items: u32, introduced: u32, new_per_lesson: u32, finished: u32) -> u32 {
    let unintroduced = items.saturating_sub(introduced);
    let per_lesson = new_per_lesson.max(1);
    finished + unintroduced.div_ceil(per_lesson).max(1)
}

/// About how many minutes a session of `exercises` takes: about 10 seconds an exercise, as
/// measured in testing, rounded up and never under 1.
pub fn minutes_for(exercises: u32) -> u32 {
    exercises.div_ceil(6).max(1)
}

/// Whether a session took the day across the daily goal: the day was below the goal before the
/// session's XP and at or above it after. True for exactly one session a day (the goal setting
/// at that moment counts).
pub fn goal_crossed(daily_xp: u32, session_xp: u32, goal: u32) -> bool {
    daily_xp.saturating_sub(session_xp) < goal && goal <= daily_xp
}

/// The string key of the line the onboarding Daily goal step shows under the choices for `goal`
/// XP: how much a lesson earns (1 XP for each right answer, 10 for a finished lesson, 5 more
/// with no mistakes) and what the goal comes to in lessons and minutes (a lesson of 12
/// exercises took about 2 minutes in testing). A goal the step does not offer gets the nearest
/// one below it, and the lowest line when it is under 10.
pub fn xp_goal_line(goal: u32) -> &'static str {
    match goal {
        0..=19 => "onboarding.goal.line_10",
        20..=29 => "onboarding.goal.line_20",
        30..=49 => "onboarding.goal.line_30",
        _ => "onboarding.goal.line_50",
    }
}

/// A skill's can-do line ("I can say my name and ask someone their name.") told to the learner
/// once the skill is mastered: "You can now say your name and ask someone their name." Words
/// for the speaker become words for the learner; a line that does not start "I can " is
/// returned as it is. "small words for me, him, her and them" keeps its "me", which names the
/// word being taught, not the learner.
pub fn can_now(can_do: &str) -> String {
    let Some(rest) = can_do.strip_prefix("I can ") else {
        return can_do.to_string();
    };
    let mut words: Vec<String> = Vec::new();
    let tokens: Vec<&str> = rest.split(' ').collect();
    let mut i = 0;
    while i < tokens.len() {
        let token = tokens[i];
        let (word, tail) = split_punctuation(token);
        let next = tokens.get(i + 1).map(|t| split_punctuation(t).0);
        let swapped = match (word, next) {
            ("I", Some("am")) => {
                i += 1;
                let (_, am_tail) = split_punctuation(tokens[i]);
                // "where I am or was" reads "where you are or were".
                if tokens.get(i + 1) == Some(&"or")
                    && tokens.get(i + 2).map(|t| split_punctuation(t).0) == Some("was")
                {
                    let (_, was_tail) = split_punctuation(tokens[i + 2]);
                    i += 2;
                    format!("you are or were{was_tail}")
                } else {
                    format!("you are{am_tail}")
                }
            }
            ("I", Some("was")) => {
                i += 1;
                let (_, was_tail) = split_punctuation(tokens[i]);
                format!("you were{was_tail}")
            }
            ("I", _) => format!("you{tail}"),
            ("I'm", _) => format!("you're{tail}"),
            ("my", _) => format!("your{tail}"),
            ("mine", _) => format!("yours{tail}"),
            ("myself", _) => format!("yourself{tail}"),
            ("me", Some("him")) if tail == "," => token.to_string(),
            ("me", _) => format!("you{tail}"),
            _ => token.to_string(),
        };
        words.push(swapped);
        i += 1;
    }
    format!("You can now {}", words.join(" "))
}

/// A word and the punctuation after it: ("name", ".") for "name.".
fn split_punctuation(token: &str) -> (&str, &str) {
    let end = token
        .char_indices()
        .rev()
        .take_while(|(_, c)| matches!(c, '.' | ',' | ';' | ':' | '!' | '?'))
        .last()
        .map_or(token.len(), |(i, _)| i);
    token.split_at(end)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_goal_line_follows_the_goal() {
        assert_eq!(xp_goal_line(10), "onboarding.goal.line_10");
        assert_eq!(xp_goal_line(20), "onboarding.goal.line_20");
        assert_eq!(xp_goal_line(30), "onboarding.goal.line_30");
        assert_eq!(xp_goal_line(50), "onboarding.goal.line_50");
        assert_eq!(xp_goal_line(25), "onboarding.goal.line_20");
        assert_eq!(xp_goal_line(0), "onboarding.goal.line_10");
        assert_eq!(xp_goal_line(120), "onboarding.goal.line_50");
    }

    #[test]
    fn lessons_about_counts_what_is_left() {
        assert_eq!(lessons_about(17, 0, 5, 0), 4);
        assert_eq!(lessons_about(17, 5, 5, 1), 4);
        assert_eq!(lessons_about(17, 17, 5, 4), 5);
        assert_eq!(
            lessons_about(0, 0, 5, 0),
            1,
            "an empty skill still has its one lesson"
        );
        assert_eq!(
            lessons_about(9, 0, 0, 0),
            9,
            "a zero setting counts as one a lesson"
        );
    }

    #[test]
    fn the_goal_is_crossed_once() {
        assert!(goal_crossed(27, 12, 20), "15 then 27");
        assert!(!goal_crossed(39, 12, 20), "already past");
        assert!(goal_crossed(25, 25, 20), "a first session past the goal");
        assert!(!goal_crossed(19, 19, 20), "still short");
        assert!(goal_crossed(20, 5, 20), "exactly at the goal");
    }

    #[test]
    fn can_do_lines_speak_to_the_learner() {
        assert_eq!(
            can_now("I can say my name and ask someone their name."),
            "You can now say your name and ask someone their name."
        );
        assert_eq!(
            can_now("I can say that I am hungry, thirsty, hot or cold and talk about meals."),
            "You can now say that you are hungry, thirsty, hot or cold and talk about meals."
        );
        assert_eq!(
            can_now("I can say what I did yesterday and what I was doing."),
            "You can now say what you did yesterday and what you were doing."
        );
        assert_eq!(
            can_now("I can say where I am going and where I am or was, in town or in the country."),
            "You can now say where you are going and where you are or were, in town or in the country."
        );
        assert_eq!(
            can_now("I can say how I enjoy myself and what is mine."),
            "You can now say how you enjoy yourself and what is yours."
        );
        assert_eq!(
            can_now("I can use small words for me, him, her and them instead of repeating a name."),
            "You can now use small words for me, him, her and them instead of repeating a name."
        );
        assert_eq!(
            can_now("I can tell someone about something that happened to me."),
            "You can now tell someone about something that happened to you."
        );
        assert_eq!(can_now("Order a coffee."), "Order a coffee.");
    }

    #[test]
    fn minutes_round_up() {
        assert_eq!(minutes_for(12), 2);
        assert_eq!(minutes_for(6), 1);
        assert_eq!(minutes_for(20), 4);
        assert_eq!(minutes_for(0), 1);
    }
}
