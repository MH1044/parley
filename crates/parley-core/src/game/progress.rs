//! How far along a skill is, for the path's Next card and the skill page
//! (docs/modules/15-lesson-flow.md, Design notes).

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

#[cfg(test)]
mod tests {
    use super::*;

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
    fn minutes_round_up() {
        assert_eq!(minutes_for(12), 2);
        assert_eq!(minutes_for(6), 1);
        assert_eq!(minutes_for(20), 4);
        assert_eq!(minutes_for(0), 1);
    }
}
