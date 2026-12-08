use std::{env, time::Duration};

use axum::{
    Extension, Json,
    Router,
    extract::{Request, State},
    http::{HeaderValue, Method, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::get,
};
use tower_http::cors::CorsLayer;

use crate::{
    app::state::AppState,
    http::{
        error::{ApiError, api_error},
        handlers,
        middleware::{
            authentication::{CurrentUser, require_auth},
            authorization::require_admin_role,
        },
    },
};

pub fn build_router(state: AppState) -> Router {
    // 需要管理员身份才能访问的运维监控接口。
    // require_auth 必须在 require_admin_role 外层执行，先建立 CurrentUser，
    // 再由管理员中间件读取当前用户角色。
    let admin_routes = Router::new()
        .route("/api/metrics", get(handlers::metrics::get_metrics))
        .route("/metrics", get(handlers::metrics::prometheus_metrics))
        .route_layer(middleware::from_fn(require_admin_role))
        .route_layer(middleware::from_fn_with_state(
            state.clone(),
            require_auth,
        ));

    // 需要登录才能访问的普通用户接口。
    let protected_routes = Router::new()
        .route(
            "/api/backtests",
            get(handlers::backtests::list_backtests).post(handlers::backtests::create_backtest),
        )
        .route(
            "/api/backtests/{id}",
            get(handlers::backtests::get_backtest),
        )
        .route(
            "/api/auth/logout",
            axum::routing::post(handlers::auth::logout),
        )
        .route(
            "/api/auth/logout-all",
            axum::routing::post(handlers::auth::logout_all),
        )
        .route("/api/auth/me", get(handlers::auth::me))
        .route(
            "/api/datasets",
            get(handlers::datasets::list_datasets).post(handlers::datasets::create_dataset),
        )
        .route_layer(middleware::from_fn_with_state(
            state.clone(),
            limit_resource_reads,
        ))
        .route_layer(middleware::from_fn_with_state(state.clone(), require_auth));

    // 不需要登录的接口。
    Router::new()
        .route("/api/health", get(handlers::health::health))
        // 登录接口不能放进 protected_routes，否则用户还没登录就无法登录。
        .route(
            "/api/auth/login",
            axum::routing::post(handlers::auth::login),
        )
        .route(
            "/api/auth/register",
            axum::routing::post(handlers::auth::register),
        )
        .merge(protected_routes)
        .merge(admin_routes)
        .with_state(state)
        .layer(cors_layer())
}

/// 只允许配置列表中的网页来源跨域访问。
///
/// 未配置时仅允许本地 Vite 开发地址；空配置或非法 Origin 会在启动时失败，
/// 不会退回到允许所有来源。
fn cors_layer() -> CorsLayer {
    let configured = env::var("RUST_QUANT_CORS_ALLOWED_ORIGINS")
        .unwrap_or_else(|_| "http://localhost:5173".to_string());

    let origins: Vec<HeaderValue> = configured
        .split(',')
        .map(str::trim)
        .filter(|origin| !origin.is_empty())
        .map(|origin| {
            origin.parse::<HeaderValue>().unwrap_or_else(|_| {
                panic!("RUST_QUANT_CORS_ALLOWED_ORIGINS 包含非法 Origin: {origin}")
            })
        })
        .collect();

    assert!(
        !origins.is_empty(),
        "RUST_QUANT_CORS_ALLOWED_ORIGINS 不能为空；请配置明确的前端 Origin"
    );

    CorsLayer::new()
        .allow_origin(origins)
        .allow_methods([Method::GET, Method::POST, Method::OPTIONS])
        .allow_headers([header::AUTHORIZATION, header::CONTENT_TYPE])
        .expose_headers([header::RETRY_AFTER])
        .max_age(Duration::from_secs(3600))
}


/// 对已认证用户的资源读取和创建操作进行统一限流。
///
/// 读取额度：每用户每 60 秒 60 次；
/// 创建额度：每用户每 60 秒创建 5 个回测任务、5 个数据集。
async fn limit_resource_reads(
    State(state): State<AppState>,
    Extension(current_user): Extension<CurrentUser>,
    request: Request,
    next: Next,
) -> Result<Response, (StatusCode, Json<ApiError>)> {
    let path = request.uri().path();
    let method = request.method();

    let retry_after = if method == Method::GET
        && (path == "/api/datasets"
            || path == "/api/backtests"
            || path.starts_with("/api/backtests/"))
    {
        state
            .login_rate_limiter
            .check_resource_read(current_user.user_id)
            .await
    } else if method == Method::POST && path == "/api/backtests" {
        state
            .login_rate_limiter
            .check_backtest_create(current_user.user_id)
            .await
    } else if method == Method::POST && path == "/api/datasets" {
        state
            .login_rate_limiter
            .check_dataset_create(current_user.user_id)
            .await
    } else {
        return Ok(next.run(request).await);
    }
    .map_err(|_| {
        api_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "资源访问服务暂时不可用，请稍后重试",
        )
    })?;

    if let Some(seconds) = retry_after {
        return Ok((
            StatusCode::TOO_MANY_REQUESTS,
            [(header::RETRY_AFTER, seconds.to_string())],
            Json(ApiError {
                error: "操作过于频繁，请稍后再试".to_string(),
            }),
        )
            .into_response());
    }

    Ok(next.run(request).await)
}
