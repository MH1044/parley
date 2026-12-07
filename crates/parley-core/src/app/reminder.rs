//! The daily reminder's check (module 20): the desktop crate asks once a minute and shows what
//! comes back as one notification. It reads only this computer's data and sends nothing (I3).

use super::{Parley, open_store};
use crate::api::language_name;
use crate::content::Lang;
use crate::env::{LocalDate, local_date, local_minute};
use crate::error::AppError;
use crate::game::reminder_due;

/// The `meta` key of the last reminder's local date, so a restart the same evening does not
/// remind again.
pub const REMINDER_LAST_DATE: &str = "reminder_last_date";

/// A reminder to show: the notification's title and body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReminderNote {
    pub title: String,
    pub body: String,
}

impl Parley {
    /// The daily reminder, when it is due now (`game::reminder_due` for the active course): its
    /// text gives today's figures, "A few minutes of French today? You're at 12 of 20 XP.", and
    /// never the streak. Returning one records today in `meta`, so it comes once a day.
    pub fn reminder_check(&mut self) -> Result<Option<ReminderNote>, AppError> {
        if !self.settings.reminder.enabled {
            return Ok(None);
        }
        let Some(lang) = self
            .settings
            .active_course
            .as_deref()
            .and_then(|code| code.parse::<Lang>().ok())
        else {
            return Ok(None);
        };
        let clock = &*self.env.clock;
        let today = local_date(clock);
        let minute = local_minute(clock);
        let goal = self.settings.daily_goal_xp;
        let store = open_store(&mut self.store)?;
        let xp = store
            .daily()?
            .iter()
            .find(|row| row.local_date == today)
            .map_or(0, |row| row.xp);
        let last = store
            .meta_get(REMINDER_LAST_DATE)?
            .as_deref()
            .and_then(LocalDate::parse);
        if !reminder_due(today, minute, &self.settings.reminder, xp, goal, last) {
            return Ok(None);
        }
        store.meta_set(REMINDER_LAST_DATE, &today.to_string())?;
        Ok(Some(ReminderNote {
            title: "Parley".into(),
            body: format!(
                "A few minutes of {} today? You're at {xp} of {goal} XP.",
                language_name(lang)
            ),
        }))
    }
}
