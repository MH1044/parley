//! `placement_start`, `placement_answer` and `placement_choose` (module 18).

use parley_core::api::{CourseSummary, PlacementQuestion, PlacementStep};
use parley_core::error::AppError;
use parley_core::grading::Answer;
use tauri::State;

use crate::state::AppState;

#[tauri::command(rename_all = "snake_case")]
pub fn placement_start(
    state: State<'_, AppState>,
    lang: String,
) -> Result<PlacementQuestion, AppError> {
    state.with(|p| p.placement_start(&lang))
}

#[tauri::command(rename_all = "snake_case")]
pub fn placement_answer(
    state: State<'_, AppState>,
    session_id: String,
    answer: Answer,
) -> Result<PlacementStep, AppError> {
    state.with(|p| p.placement_answer(&session_id, &answer))
}

/// **Start at Unit {n}** or **Start at Unit 1**, once the test has ended.
#[tauri::command(rename_all = "snake_case")]
pub fn placement_choose(
    state: State<'_, AppState>,
    session_id: String,
    from_unit_one: bool,
) -> Result<CourseSummary, AppError> {
    state.with(|p| p.placement_choose(&session_id, from_unit_one))
}
