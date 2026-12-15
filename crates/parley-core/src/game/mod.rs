//! Rewards (docs/modules/03-exercise-engine-and-grading.md): XP, the daily goal, streaks with
//! earned freezes, and the weekly record. All local (ADR-0011); no hearts, energy or lesson
//! limit (invariant I8), and freezes are only earned (invariant I7).

pub mod progress;
pub mod reminder;
pub mod streak;
pub mod xp;

pub use progress::{
    can_now, goal_crossed, lessons_about, minutes_for, one_more_to_master, xp_goal_line,
};
pub use reminder::{REMINDER_WINDOW_MINUTES, reminder_due};
pub use streak::{
    DayRow, FreezeEvent, FreezeKind, StreakState, WEEKLY_RECORD, streak, weekly_record,
};
pub use xp::{SessionKind, SessionResult, XP_NO_WRONG, story_xp, xp_for};
