use axum::{
    Extension, Json,
    extract::State,
    http::StatusCode,
};
use market_data::DatasetSource;
use serde::{Deserialize, Serialize};

use crate::{
    app::state::AppState,
    http::{
        error::{ApiError, api_error},
        middleware::authentication::CurrentUser,
    },
};

#[derive(Debug, Deserialize)]
pub struct CreateDatasetHttpRequest {
    name: String,
    #[serde(default = "default_source_type")]
    source_type: String,
}

fn default_source_type() -> String {
    "csv".to_string()
}

#[derive(Debug, Serialize)]
pub struct CreatedDatasetResponse {
    id: String,
    name: String,
    rows: i64,
}

/// GET /api/datasets：只返回平台数据集和当前用户的数据集。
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

/// POST /api/datasets：创建当前登录用户自己的数据集。
///
/// 请求体不包含 owner_type 或 owner_user_id，所有权只由认证身份决定。
pub async fn create_dataset(
    State(state): State<AppState>,
    Extension(current_user): Extension<CurrentUser>,
    Json(request): Json<CreateDatasetHttpRequest>,
) -> Result<(StatusCode, Json<CreatedDatasetResponse>), (StatusCode, Json<ApiError>)> {
    let source = match request.source_type.as_str() {
        "csv" => DatasetSource::Csv,
        "tushare" => DatasetSource::Tushare,
        _ => {
            return Err(api_error(
                StatusCode::BAD_REQUEST,
                "source_type 只能是 csv 或 tushare",
            ));
        }
    };

    let dataset = state
        .datasets
        .create_dataset(current_user.user_id, request.name, source)
        .await
        .map_err(|message| {
            let status = if message.contains("数据集名称") {
                StatusCode::BAD_REQUEST
            } else {
                StatusCode::INTERNAL_SERVER_ERROR
            };
            api_error(status, message)
        })?;

    Ok((
        StatusCode::CREATED,
        Json(CreatedDatasetResponse {
            id: dataset.id,
            name: dataset.name,
            rows: dataset.rows,
        }),
    ))
}
