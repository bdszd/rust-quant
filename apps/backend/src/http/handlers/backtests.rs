use axum::{
    Extension, Json,
    extract::{Path, State},
    http::StatusCode,
};
use serde::Deserialize;

use crate::{
    app::state::AppState,
    http::{
        dto::backtest::BacktestTaskResponse,
        error::{ApiError, api_error},
        middleware::authentication::CurrentUser,
    },
    modules::backtest::{
        application::{commands::CreateBacktestCommand, error::BacktestApplicationError},
        domain::{BacktestJobConfig, ExecutionMode, StrategyConfig},
    },
};

fn default_strategy() -> String {
    "sma_cross".to_string()
}

fn default_lot_size() -> u64 {
    100
}
fn default_stamp_duty_rate() -> f64 {
    0.0005
}
fn default_min_commission() -> f64 {
    5.0
}
fn default_period() -> usize {
    14
}
fn default_window() -> usize {
    20
}
fn default_oversold() -> f64 {
    30.0
}
fn default_overbought() -> f64 {
    70.0
}
fn default_multiplier() -> f64 {
    2.0
}

#[derive(Debug, Deserialize)]
pub struct RunBacktestRequest {
    #[serde(alias = "dataset")]
    dataset_id: String,
    symbols: Vec<String>,
    start_date: String,
    end_date: String,
    initial_cash: f64,
    commission_rate: f64,
    slippage_rate: f64,
    execution_mode: String,

    #[serde(default = "default_lot_size")]
    lot_size: u64,
    #[serde(default = "default_stamp_duty_rate")]
    stamp_duty_rate: f64,
    #[serde(default = "default_min_commission")]
    min_commission: f64,
    #[serde(default = "default_strategy")]
    strategy: String,
    #[serde(default)]
    short_window: Option<usize>,
    #[serde(default)]
    long_window: Option<usize>,
    #[serde(default = "default_period")]
    period: usize,
    #[serde(default = "default_window")]
    window: usize,
    #[serde(default = "default_oversold")]
    oversold: f64,
    #[serde(default = "default_overbought")]
    overbought: f64,
    #[serde(default = "default_multiplier")]
    multiplier: f64,
}

/// POST /api/backtests
///
/// Handler 只负责 HTTP 参数解析、转换应用层命令和组织 HTTP 响应。
pub async fn create_backtest(
    State(state): State<AppState>,
    Extension(current_user): Extension<CurrentUser>,
    Json(request): Json<RunBacktestRequest>,
) -> Result<(StatusCode, Json<BacktestTaskResponse>), (StatusCode, Json<ApiError>)> {
    let request_started = std::time::Instant::now();

    let execution_mode = match request.execution_mode.as_str() {
        "next_open" => ExecutionMode::NextOpen,
        "next_close" => ExecutionMode::NextClose,
        _ => {
            return Err(api_error(
                StatusCode::BAD_REQUEST,
                "execution_mode 只能是 next_open 或 next_close",
            ));
        }
    };

    let (strategy, short_window, long_window, strategy_name) = match request.strategy.as_str() {
        "sma_cross" => {
            let short = request.short_window.unwrap_or(2);
            let long = request.long_window.unwrap_or(3);
            (StrategyConfig::SmaCross { short_window: short, long_window: long }, Some(short), Some(long), "sma_cross")
        }
        "buy_and_hold" => (StrategyConfig::BuyAndHold, None, None, "buy_and_hold"),
        "rsi_reversal" => (
            StrategyConfig::RsiReversal { period: request.period, oversold: request.oversold, overbought: request.overbought },
            None, None, "rsi_reversal",
        ),
        "bollinger_reentry" => (
            StrategyConfig::BollingerReentry { window: request.window, multiplier: request.multiplier },
            None, None, "bollinger_reentry",
        ),
        "atr_breakout" => (
            StrategyConfig::AtrBreakout { period: request.period, multiplier: request.multiplier },
            None, None, "atr_breakout",
        ),
        "roc_momentum" => (
            StrategyConfig::RocMomentum { period: request.period },
            None, None, "roc_momentum",
        ),
        "kdj_cross" => (
            StrategyConfig::KdjCross { period: request.period, oversold: request.oversold, overbought: request.overbought },
            None, None, "kdj_cross",
        ),
        "donchian_breakout" => (
            StrategyConfig::DonchianBreakout { window: request.window },
            None, None, "donchian_breakout",
        ),
        _ => return Err(api_error(
            StatusCode::BAD_REQUEST,
            "不支持的策略，可选值：sma_cross、buy_and_hold、rsi_reversal、bollinger_reentry、atr_breakout、roc_momentum、kdj_cross、donchian_breakout",
        )),
    };

    let config = BacktestJobConfig {
        dataset: request.dataset_id.clone(),
        symbols: request.symbols.clone(),
        start_date: request.start_date.clone(),
        end_date: request.end_date.clone(),
        initial_cash: request.initial_cash,
        commission_rate: request.commission_rate,
        slippage_rate: request.slippage_rate,
        lot_size: request.lot_size,
        stamp_duty_rate: request.stamp_duty_rate,
        min_commission: request.min_commission,
        execution_mode,
        strategy,
    };

    let task = state
        .backtest
        .create_task(CreateBacktestCommand {
            user_id: Some(current_user.user_id),
            config,
        })
        .await
        .map_err(|error| match error {
            BacktestApplicationError::InvalidConfig(message) => api_error(StatusCode::BAD_REQUEST, message),
            BacktestApplicationError::DatasetNotFound(dataset)
            | BacktestApplicationError::DatasetNotAccessible(dataset) => api_error(
                StatusCode::NOT_FOUND,
                format!("找不到可用的 PostgreSQL 数据集：{dataset}"),
            ),
            BacktestApplicationError::DatasetCatalog(message)
            | BacktestApplicationError::Repository(message) => {
                eprintln!("创建回测任务时发生内部错误：{message}");
                api_error(StatusCode::INTERNAL_SERVER_ERROR, "回测服务暂时不可用，请稍后重试")
            }
        })?;

    state.metrics.increment_tasks_accepted();
    state.metrics.record_duration("api_create_backtest", request_started.elapsed());

    Ok((
        StatusCode::ACCEPTED,
        Json(BacktestTaskResponse::queued(
            &task,
            request.dataset_id,
            strategy_name.to_string(),
            short_window,
            long_window,
        )),
    ))
}

/// GET /api/backtests：最近 50 条回测任务。
pub async fn list_backtests(
    State(state): State<AppState>,
    Extension(current_user): Extension<CurrentUser>,
) -> Result<Json<Vec<BacktestTaskResponse>>, (StatusCode, Json<ApiError>)> {
    let tasks = state.backtest.list_tasks(current_user.user_id, 50).await.map_err(|error| {
        eprintln!("查询回测任务列表失败：{error}");
        api_error(StatusCode::INTERNAL_SERVER_ERROR, "回测服务暂时不可用，请稍后重试")
    })?;

    Ok(Json(tasks.into_iter().map(BacktestTaskResponse::from_view).collect()))
}

/// GET /api/backtests/{id}
pub async fn get_backtest(
    State(state): State<AppState>,
    Extension(current_user): Extension<CurrentUser>,
    Path(id): Path<String>,
) -> Result<Json<BacktestTaskResponse>, (StatusCode, Json<ApiError>)> {
    let task_id = BacktestTaskResponse::parse_id(&id)
        .map_err(|_| api_error(StatusCode::BAD_REQUEST, "回测任务 ID 格式无效"))?;

    let task = state.backtest.get_task(task_id, current_user.user_id).await.map_err(|error| {
        eprintln!("查询回测任务详情失败：{error}");
        api_error(StatusCode::INTERNAL_SERVER_ERROR, "回测服务暂时不可用，请稍后重试")
    })?;

    task.map(|view| Json(BacktestTaskResponse::from_view(view)))
        .ok_or_else(|| api_error(StatusCode::NOT_FOUND, format!("找不到回测任务：{id}")))
}
