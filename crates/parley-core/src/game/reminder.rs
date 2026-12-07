//! The daily reminder's rule (docs/modules/20-warmth.md, Design notes): one gentle desktop
//! notification a day while today's goal is not met, never about the streak.

use crate::env::LocalDate;
use crate::settings::ReminderSettings;

/// How many minutes after the reminder's time it may still come: a computer asleep at that time
/// is not reminded later in the evening.
pub const REMINDER_WINDOW_MINUTES: u32 = 10;

/// Whether the reminder is due at minute `minute` of `today`: it is on, the time is at or after
/// its own and less than [`REMINDER_WINDOW_MINUTES`] past it, today's XP is below the goal, and no
/// reminder was sent today.
pub fn reminder_due(
    today: LocalDate,
    minute: u32,
    reminder: &ReminderSettings,
    today_xp: u32,
    goal_xp: u32,
    last_reminded: Option<LocalDate>,
) -> bool {
    let Some(at) = reminder.minute() else {
        return false;
    };
    reminder.enabled
        && minute >= at
        && minute < at + REMINDER_WINDOW_MINUTES
        && today_xp < goal_xp
        && last_reminded != Some(today)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: LocalDate = LocalDate {
        year: 2026,
        month: 12,
        day: 7,
    };
    const NEXT: LocalDate = LocalDate {
        year: 2026,
        month: 12,
        day: 8,
    };

    fn on() -> ReminderSettings {
        ReminderSettings {
            enabled: true,
            time: "19:00".into(),
        }
    }

    /// Module 20, acceptance test 9.
    #[test]
    fn the_reminder_comes_once_in_its_ten_minutes_while_the_goal_is_not_met() {
        let at = |h: u32, m: u32| h * 60 + m;
        assert!(!reminder_due(
            DAY,
            at(19, 0),
            &ReminderSettings::default(),
            12,
            20,
            None
        ));
        assert!(!reminder_due(DAY, at(18, 59), &on(), 12, 20, None));
        assert!(reminder_due(DAY, at(19, 0), &on(), 12, 20, None));
        assert!(reminder_due(DAY, at(19, 9), &on(), 12, 20, None));
        assert!(!reminder_due(DAY, at(19, 10), &on(), 12, 20, None));
        assert!(!reminder_due(DAY, at(19, 0), &on(), 20, 20, None));
        assert!(!reminder_due(DAY, at(19, 0), &on(), 12, 20, Some(DAY)));
        assert!(reminder_due(NEXT, at(19, 0), &on(), 0, 20, Some(DAY)));
        let bad = ReminderSettings {
            enabled: true,
            time: "7pm".into(),
        };
        assert!(!reminder_due(DAY, at(19, 0), &bad, 12, 20, None));
    }
}
