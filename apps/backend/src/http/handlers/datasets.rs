use axum::{Json, extract::State, http::StatusCode, Extension};

use crate::{
    app::state::AppState,
    http::{error::{ApiError, api_error}, middleware::authentication::CurrentUser},
};

pub async fn list_datasets(
    State(state): State<AppState>,
    Extension(current_user): Extension<CurrentUser>,
) -> Result<
    Json<Vec<crate::modules::dataset::application::query::DatasetSummary>>,
    (StatusCode, Json<ApiError>),
> {
    let datasets = state
        .datasets
        .list_datasets(current_user.user_id)
        .await
        .map_err(|message| api_error(StatusCode::INTERNAL_SERVER_ERROR, message))?;

    Ok(Json(datasets))
}
