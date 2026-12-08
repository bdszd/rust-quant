use std::sync::Arc;

use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode, header},
};
use identity::{
    auth::{AuthenticationService, RegistrationService},
    user::{UserRepository, UserStatus},
};
use quant_backend::{
    app::{router::build_router, state::AppState},
    infrastructure::security::login_rate_limiter::LoginRateLimiter,
    modules::{
        backtest::{
            application::BacktestApplicationService,
            infrastructure::postgres_repository::PgBacktestRepository,
        },
        dataset::{
            application::DatasetApplicationService,
            infrastructure::postgres_catalog::PgDatasetCatalog,
        },
    },
    observability::metrics::Metrics,
};
use sqlx::PgPool;
use tower::ServiceExt;

fn test_app(pool: PgPool) -> axum::Router {
    let repository = Arc::new(PgBacktestRepository::new(pool.clone()));

    let market_data_repository: Arc<dyn market_data::MarketDataRepository> =
        Arc::new(market_data::PostgresRepository::new(pool.clone()));

    let backtest = Arc::new(BacktestApplicationService::new(
        repository,
        market_data_repository.clone(),
    ));
    let datasets = Arc::new(DatasetApplicationService::new(Arc::new(
        PgDatasetCatalog::new(market_data_repository),
    )));

    let state = AppState {
        db: pool.clone(),
        metrics: Arc::new(Metrics::new(0)),
        backtest,
        datasets,
        authentication: AuthenticationService::new(pool.clone()),
        registration: RegistrationService::new(pool.clone()),
        login_rate_limiter: LoginRateLimiter::new(pool),
    };

    build_router(state)
}

async fn send(app: &axum::Router, mut request: Request<Body>) -> axum::response::Response {
    request.extensions_mut().insert(axum::extract::ConnectInfo(
        "127.0.0.1:40000".parse::<std::net::SocketAddr>().unwrap(),
    ));
    app.clone().oneshot(request).await.unwrap()
}

fn json_request(method: &str, uri: &str, body: serde_json::Value) -> Request<Body> {
    Request::builder()
        .method(method)
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_string()))
        .unwrap()
}

#[sqlx::test(migrations = "./migrations")]
async fn auth_http_endpoints_complete_the_login_lifecycle(pool: PgPool) {
    let app = test_app(pool);

    // 未登录访问受保护接口，必须在进入 Handler 前被拒绝。
    let response = send(
        &app,
        Request::builder()
            .uri("/api/auth/me")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

    let response = send(
        &app,
        Request::builder()
            .uri("/api/backtests")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

    // 注册。
    let response = send(
        &app,
        json_request(
            "POST",
            "/api/auth/register",
            serde_json::json!({
                "username": "http_auth_user",
                "email": "http-auth@example.test",
                "password": "correct-horse-battery"
            }),
        ),
    )
    .await;
    assert_eq!(response.status(), StatusCode::CREATED);
    let registered: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(registered["username"], "http_auth_user");
    assert_eq!(registered["email"], "http-auth@example.test");
    assert!(registered.get("password").is_none());

    // 登录并取得 Bearer Token。
    let response = send(
        &app,
        json_request(
            "POST",
            "/api/auth/login",
            serde_json::json!({
                "identifier": "http_auth_user",
                "password": "correct-horse-battery"
            }),
        ),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let login: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap()).unwrap();
    let token = login["token"].as_str().unwrap().to_string();
    assert!(!token.is_empty());

    // /me 只能通过有效 Token 访问，并且不会返回敏感凭据。
    let response = send(
        &app,
        Request::builder()
            .uri("/api/auth/me")
            .header(header::AUTHORIZATION, format!("Bearer {token}"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let me: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(me["id"], registered["id"]);
    assert_eq!(me["username"], "http_auth_user");
    assert!(me.get("password_hash").is_none());

    // 退出当前会话后，原 Token 立即失效。
    let response = send(
        &app,
        Request::builder()
            .method("POST")
            .uri("/api/auth/logout")
            .header(header::AUTHORIZATION, format!("Bearer {token}"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);

    let response = send(
        &app,
        Request::builder()
            .uri("/api/auth/me")
            .header(header::AUTHORIZATION, format!("Bearer {token}"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

    // 重新登录两次，验证 HTTP 的 logout-all 会撤销该用户所有设备的会话。
    let login_payload = serde_json::json!({
        "identifier": "http_auth_user",
        "password": "correct-horse-battery"
    });
    let response = send(
        &app,
        json_request("POST", "/api/auth/login", login_payload.clone()),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let second_token: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap()).unwrap();

    let response = send(&app, json_request("POST", "/api/auth/login", login_payload)).await;
    assert_eq!(response.status(), StatusCode::OK);
    let third_token: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap()).unwrap();

    let response = send(
        &app,
        Request::builder()
            .method("POST")
            .uri("/api/auth/logout-all")
            .header(
                header::AUTHORIZATION,
                format!("Bearer {}", second_token["token"].as_str().unwrap()),
            )
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);

    let response = send(
        &app,
        Request::builder()
            .uri("/api/auth/me")
            .header(
                header::AUTHORIZATION,
                format!("Bearer {}", third_token["token"].as_str().unwrap()),
            )
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[sqlx::test(migrations = "./migrations")]
async fn duplicate_registration_returns_conflict(pool: PgPool) {
    let app = test_app(pool);

    let payload = serde_json::json!({
        "username": "duplicate_http_user",
        "email": "duplicate-http@example.test",
        "password": "correct-horse-battery"
    });

    let first = send(
        &app,
        json_request("POST", "/api/auth/register", payload.clone()),
    )
    .await;
    assert_eq!(first.status(), StatusCode::CREATED);

    let second = send(&app, json_request("POST", "/api/auth/register", payload)).await;
    assert_eq!(second.status(), StatusCode::CONFLICT);
}

#[sqlx::test(migrations = "./migrations")]
async fn login_does_not_reveal_disabled_account_status(pool: PgPool) {
    let app = test_app(pool.clone());

    let response = send(
        &app,
        json_request(
            "POST",
            "/api/auth/register",
            serde_json::json!({
                "username": "disabled_http_user",
                "email": "disabled-http@example.test",
                "password": "correct-horse-battery"
            }),
        ),
    )
    .await;
    assert_eq!(response.status(), StatusCode::CREATED);

    let user = UserRepository::new(pool.clone())
        .find_by_username("disabled_http_user")
        .await
        .unwrap()
        .expect("registered user should exist");

    UserRepository::new(pool)
        .update_status(user.id, UserStatus::Disabled)
        .await
        .unwrap()
        .expect("user should exist");

    let disabled_response = send(
        &app,
        json_request(
            "POST",
            "/api/auth/login",
            serde_json::json!({
                "identifier": "disabled_http_user",
                "password": "correct-horse-battery"
            }),
        ),
    )
    .await;

    let invalid_password_response = send(
        &app,
        json_request(
            "POST",
            "/api/auth/login",
            serde_json::json!({
                "identifier": "disabled_http_user",
                "password": "wrong-password"
            }),
        ),
    )
    .await;

    assert_eq!(disabled_response.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(invalid_password_response.status(), StatusCode::UNAUTHORIZED);

    let disabled_body = to_bytes(disabled_response.into_body(), usize::MAX)
        .await
        .unwrap();
    let invalid_password_body = to_bytes(invalid_password_response.into_body(), usize::MAX)
        .await
        .unwrap();
    assert_eq!(disabled_body, invalid_password_body);
}

#[sqlx::test(migrations = "./migrations")]
async fn login_is_rate_limited_after_ten_attempts(pool: PgPool) {
    let app = test_app(pool);

    let registration = send(
        &app,
        json_request(
            "POST",
            "/api/auth/register",
            serde_json::json!({
                "username": "rate_limited_user",
                "email": "rate-limited@example.test",
                "password": "correct-horse-battery"
            }),
        ),
    )
    .await;
    assert_eq!(registration.status(), StatusCode::CREATED);

    for attempt in 1..=10 {
        let response = send(
            &app,
            json_request(
                "POST",
                "/api/auth/login",
                serde_json::json!({
                    "identifier": "rate_limited_user",
                    "password": "wrong-password"
                }),
            ),
        )
        .await;
        assert_eq!(
            response.status(),
            StatusCode::UNAUTHORIZED,
            "attempt {attempt} should still be allowed"
        );
    }

    let response = send(
        &app,
        json_request(
            "POST",
            "/api/auth/login",
            serde_json::json!({
                "identifier": "rate_limited_user",
                "password": "wrong-password"
            }),
        ),
    )
    .await;
    assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
    assert!(response.headers().get(header::RETRY_AFTER).is_some());
}

#[sqlx::test(migrations = "./migrations")]
async fn cors_only_allows_configured_origins(pool: PgPool) {
    let app = test_app(pool);

    let allowed = send(
        &app,
        Request::builder()
            .method("OPTIONS")
            .uri("/api/auth/login")
            .header(header::ORIGIN, "http://localhost:5173")
            .header(header::ACCESS_CONTROL_REQUEST_METHOD, "POST")
            .header(
                header::ACCESS_CONTROL_REQUEST_HEADERS,
                "authorization,content-type",
            )
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(
        allowed
            .headers()
            .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
            .unwrap(),
        "http://localhost:5173"
    );

    let denied = send(
        &app,
        Request::builder()
            .method("OPTIONS")
            .uri("/api/auth/login")
            .header(header::ORIGIN, "https://attacker.example")
            .header(header::ACCESS_CONTROL_REQUEST_METHOD, "POST")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert!(
        denied
            .headers()
            .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
            .is_none()
    );
}


#[sqlx::test(migrations = "./migrations")]
async fn dataset_list_is_authenticated_and_scoped_to_owner(pool: PgPool) {
    let app = test_app(pool.clone());

    // 未登录用户不能读取数据集目录。
    let response = send(
        &app,
        Request::builder()
            .uri("/api/datasets")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

    async fn register_and_login(
        app: &axum::Router,
        username: &str,
        email: &str,
    ) -> (String, String) {
        let response = send(
            app,
            json_request(
                "POST",
                "/api/auth/register",
                serde_json::json!({
                    "username": username,
                    "email": email,
                    "password": "correct-horse-battery"
                }),
            ),
        )
        .await;
        assert_eq!(response.status(), StatusCode::CREATED);

        let registered: serde_json::Value = serde_json::from_slice(
            &to_bytes(response.into_body(), usize::MAX).await.unwrap(),
        )
        .unwrap();
        let user_id = registered["id"].as_str().unwrap().to_owned();

        let response = send(
            app,
            json_request(
                "POST",
                "/api/auth/login",
                serde_json::json!({
                    "identifier": username,
                    "password": "correct-horse-battery"
                }),
            ),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);

        let login: serde_json::Value = serde_json::from_slice(
            &to_bytes(response.into_body(), usize::MAX).await.unwrap(),
        )
        .unwrap();
        (user_id, login["token"].as_str().unwrap().to_owned())
    }

    let (user_a_id, token_a) =
        register_and_login(&app, "dataset_owner_a", "dataset-owner-a@example.test").await;
    let (user_b_id, token_b) =
        register_and_login(&app, "dataset_owner_b", "dataset-owner-b@example.test").await;

    let platform_dataset = uuid::Uuid::new_v4();
    let user_a_dataset = uuid::Uuid::new_v4();
    let user_b_dataset = uuid::Uuid::new_v4();

    sqlx::query(
        "INSERT INTO market_datasets (id, name, owner_type, owner_user_id, source_type) VALUES ($1, $2, 'platform', NULL, 'csv')",
    )
    .bind(platform_dataset)
    .bind("Platform dataset")
    .execute(&pool)
    .await
    .unwrap();

    for (dataset_id, name, owner_id) in [
        (user_a_dataset, "User A dataset", user_a_id.as_str()),
        (user_b_dataset, "User B dataset", user_b_id.as_str()),
    ] {
        sqlx::query(
            "INSERT INTO market_datasets (id, name, owner_type, owner_user_id, source_type) VALUES ($1, $2, 'user', $3, 'csv')",
        )
        .bind(dataset_id)
        .bind(name)
        .bind(uuid::Uuid::parse_str(owner_id).unwrap())
        .execute(&pool)
        .await
        .unwrap();
    }

    // 用户 A：平台数据集 + A 自己的数据集，不包含 B 的数据集。
    let response = send(
        &app,
        Request::builder()
            .uri("/api/datasets")
            .header(header::AUTHORIZATION, format!("Bearer {token_a}"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let datasets_a: serde_json::Value = serde_json::from_slice(
        &to_bytes(response.into_body(), usize::MAX).await.unwrap(),
    )
    .unwrap();
    let names_a: Vec<&str> = datasets_a
        .as_array()
        .unwrap()
        .iter()
        .map(|dataset| dataset["name"].as_str().unwrap())
        .collect();
    assert!(names_a.contains(&"Platform dataset"));
    assert!(names_a.contains(&"User A dataset"));
    assert!(!names_a.contains(&"User B dataset"));

    // 用户 B：平台数据集 + B 自己的数据集，不包含 A 的数据集。
    let response = send(
        &app,
        Request::builder()
            .uri("/api/datasets")
            .header(header::AUTHORIZATION, format!("Bearer {token_b}"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let datasets_b: serde_json::Value = serde_json::from_slice(
        &to_bytes(response.into_body(), usize::MAX).await.unwrap(),
    )
    .unwrap();
    let names_b: Vec<&str> = datasets_b
        .as_array()
        .unwrap()
        .iter()
        .map(|dataset| dataset["name"].as_str().unwrap())
        .collect();
    assert!(names_b.contains(&"Platform dataset"));
    assert!(names_b.contains(&"User B dataset"));
    assert!(!names_b.contains(&"User A dataset"));
}


#[sqlx::test(migrations = "./migrations")]
async fn dataset_creation_is_authenticated_and_owner_is_server_controlled(pool: PgPool) {
    let app = test_app(pool.clone());

    // 未登录用户不能创建数据集。
    let response = send(
        &app,
        json_request(
            "POST",
            "/api/datasets",
            serde_json::json!({ "name": "Unauthenticated dataset" }),
        ),
    )
    .await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

    async fn register_and_login(
        app: &axum::Router,
        username: &str,
        email: &str,
    ) -> (uuid::Uuid, String) {
        let response = send(
            app,
            json_request(
                "POST",
                "/api/auth/register",
                serde_json::json!({
                    "username": username,
                    "email": email,
                    "password": "correct-horse-battery"
                }),
            ),
        )
        .await;
        assert_eq!(response.status(), StatusCode::CREATED);
        let registered: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap())
                .unwrap();
        let user_id = uuid::Uuid::parse_str(registered["id"].as_str().unwrap()).unwrap();

        let response = send(
            app,
            json_request(
                "POST",
                "/api/auth/login",
                serde_json::json!({
                    "identifier": username,
                    "password": "correct-horse-battery"
                }),
            ),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
        let login: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap())
                .unwrap();
        (user_id, login["token"].as_str().unwrap().to_owned())
    }

    let (user_a_id, token_a) =
        register_and_login(&app, "dataset_create_a", "dataset-create-a@example.test").await;
    let (user_b_id, token_b) =
        register_and_login(&app, "dataset_create_b", "dataset-create-b@example.test").await;

    // 即使客户端尝试提交 platform / 其他用户的 owner 信息，
    // Handler DTO 也不会读取这些字段，应用层始终使用认证用户 ID。
    let mut create_request = json_request(
        "POST",
        "/api/datasets",
        serde_json::json!({
            "name": "Private dataset A",
            "source_type": "csv",
            "owner_type": "platform",
            "owner_user_id": user_b_id
        }),
    );
    create_request.headers_mut().insert(
        header::AUTHORIZATION,
        format!("Bearer {token_a}").parse().unwrap(),
    );
    let response = send(&app, create_request).await;
    assert_eq!(response.status(), StatusCode::CREATED);
    let created: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap())
            .unwrap();
    let dataset_id = uuid::Uuid::parse_str(created["id"].as_str().unwrap()).unwrap();
    assert_eq!(created["name"], "Private dataset A");
    assert_eq!(created["rows"], 0);

    let owner: (String, Option<uuid::Uuid>) = sqlx::query_as(
        "SELECT owner_type, owner_user_id FROM market_datasets WHERE id = $1",
    )
    .bind(dataset_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(owner.0, "user");
    assert_eq!(owner.1, Some(user_a_id));

    // B 登录后只能看到平台数据集和自己的数据集，不能看到 A 新建的数据集。
    let response = send(
        &app,
        Request::builder()
            .uri("/api/datasets")
            .header(header::AUTHORIZATION, format!("Bearer {token_b}"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let datasets_b: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap())
            .unwrap();
    assert!(
        !datasets_b
            .as_array()
            .unwrap()
            .iter()
            .any(|dataset| dataset["id"] == created["id"])
    );
}


#[sqlx::test(migrations = "./migrations")]
async fn metrics_endpoints_require_admin_role(pool: PgPool) {
    let app = test_app(pool.clone());

    // 未登录请求不能读取 JSON 或 Prometheus 监控数据。
    for uri in ["/api/metrics", "/metrics"] {
        let response = send(
            &app,
            Request::builder()
                .uri(uri)
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED, "{uri}");
    }

    // 注册普通用户并登录。
    let response = send(
        &app,
        json_request(
            "POST",
            "/api/auth/register",
            serde_json::json!({
                "username": "metrics_access_user",
                "email": "metrics-access@example.test",
                "password": "correct-horse-battery"
            }),
        ),
    )
    .await;
    assert_eq!(response.status(), StatusCode::CREATED);
    let registered: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap())
            .unwrap();
    let user_id = uuid::Uuid::parse_str(registered["id"].as_str().unwrap()).unwrap();

    let response = send(
        &app,
        json_request(
            "POST",
            "/api/auth/login",
            serde_json::json!({
                "identifier": "metrics_access_user",
                "password": "correct-horse-battery"
            }),
        ),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let login: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap())
            .unwrap();
    let token = login["token"].as_str().unwrap();

    // 普通客户即使已登录，也不能读取内部运行指标。
    for uri in ["/api/metrics", "/metrics"] {
        let response = send(
            &app,
            Request::builder()
                .uri(uri)
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(response.status(), StatusCode::FORBIDDEN, "{uri}");
    }

    // 角色由服务端数据库决定。将该用户提升为管理员后，同一会话即可访问。
    sqlx::query("UPDATE users SET role = 'admin' WHERE id = $1")
        .bind(user_id)
        .execute(&pool)
        .await
        .unwrap();

    for uri in ["/api/metrics", "/metrics"] {
        let response = send(
            &app,
            Request::builder()
                .uri(uri)
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK, "{uri}");
    }
}


#[sqlx::test(migrations = "./migrations")]
async fn registration_is_rate_limited_by_client_ip(pool: PgPool) {
    let app = test_app(pool);

    // 即使注册数据本身无效，也会计入来源 IP 的请求次数，
    // 防止攻击者通过反复提交无效数据绕过注册入口限流。
    for attempt in 1..=10 {
        let response = send(
            &app,
            json_request(
                "POST",
                "/api/auth/register",
                serde_json::json!({
                    "username": format!("rate_register_{attempt}"),
                    "email": format!("rate-register-{attempt}@example.test"),
                    "password": "short"
                }),
            ),
        )
        .await;
        assert_eq!(
            response.status(),
            StatusCode::BAD_REQUEST,
            "attempt {attempt} should reach registration validation"
        );
    }

    let response = send(
        &app,
        json_request(
            "POST",
            "/api/auth/register",
            serde_json::json!({
                "username": "rate_register_blocked",
                "email": "rate-register-blocked@example.test",
                "password": "short"
            }),
        ),
    )
    .await;
    assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
    assert!(response.headers().get(header::RETRY_AFTER).is_some());
}

#[sqlx::test(migrations = "./migrations")]
async fn registration_rejects_passwords_over_128_bytes(pool: PgPool) {
    let app = test_app(pool);

    let response = send(
        &app,
        json_request(
            "POST",
            "/api/auth/register",
            serde_json::json!({
                "username": "oversized_password_user",
                "email": "oversized-password@example.test",
                "password": "a".repeat(129)
            }),
        ),
    )
    .await;

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let error: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert!(
        error["error"]
            .as_str()
            .unwrap()
            .contains("password cannot exceed 128 bytes")
    );
}


#[sqlx::test(migrations = "./migrations")]
async fn login_ip_limit_applies_across_different_accounts(pool: PgPool) {
    let app = test_app(pool);

    // 使用不同账号标识，验证 IP 额度是跨账号共享的，而不是每个账号各算一份。
    for attempt in 1..=60 {
        let response = send(
            &app,
            json_request(
                "POST",
                "/api/auth/login",
                serde_json::json!({
                    "identifier": format!("nonexistent-user-{attempt}"),
                    "password": "wrong-password"
                }),
            ),
        )
        .await;
        assert_eq!(
            response.status(),
            StatusCode::UNAUTHORIZED,
            "attempt {attempt} should still be allowed"
        );
    }

    let response = send(
        &app,
        json_request(
            "POST",
            "/api/auth/login",
            serde_json::json!({
                "identifier": "another-nonexistent-user",
                "password": "wrong-password"
            }),
        ),
    )
    .await;
    assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
    assert!(response.headers().get(header::RETRY_AFTER).is_some());
}

#[sqlx::test(migrations = "./migrations")]
async fn successful_login_resets_account_limit_but_keeps_ip_limit(pool: PgPool) {
    let app = test_app(pool);

    let registration = send(
        &app,
        json_request(
            "POST",
            "/api/auth/register",
            serde_json::json!({
                "username": "login_reset_user",
                "email": "login-reset@example.test",
                "password": "correct-horse-battery"
            }),
        ),
    )
    .await;
    assert_eq!(registration.status(), StatusCode::CREATED);

    // 累计 9 次错误尝试，仍未触发账号限流，因此正确密码仍有机会完成认证。
    for attempt in 1..=9 {
        let response = send(
            &app,
            json_request(
                "POST",
                "/api/auth/login",
                serde_json::json!({
                    "identifier": "login_reset_user",
                    "password": "wrong-password"
                }),
            ),
        )
        .await;
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED, "{attempt}");
    }

    // 成功登录后清除该账号的尝试计数。
    let success = send(
        &app,
        json_request(
            "POST",
            "/api/auth/login",
            serde_json::json!({
                "identifier": "login_reset_user",
                "password": "correct-horse-battery"
            }),
        ),
    )
    .await;
    assert_eq!(success.status(), StatusCode::OK);

    // 如果账号计数没有清零，这组请求会在第 2 次失败时触发限流。
    // 正常情况下，成功登录后可重新进行完整的 10 次尝试。
    for attempt in 1..=10 {
        let response = send(
            &app,
            json_request(
                "POST",
                "/api/auth/login",
                serde_json::json!({
                    "identifier": "login_reset_user",
                    "password": "wrong-password"
                }),
            ),
        )
        .await;
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED, "{attempt}");
    }

    let blocked = send(
        &app,
        json_request(
            "POST",
            "/api/auth/login",
            serde_json::json!({
                "identifier": "login_reset_user",
                "password": "wrong-password"
            }),
        ),
    )
    .await;
    assert_eq!(blocked.status(), StatusCode::TOO_MANY_REQUESTS);
}


#[sqlx::test(migrations = "./migrations")]
async fn resource_reads_are_rate_limited_per_user(pool: PgPool) {
    let app = test_app(pool);

    async fn register_and_login(app: &axum::Router, username: &str) -> String {
        let response = send(
            app,
            json_request(
                "POST",
                "/api/auth/register",
                serde_json::json!({
                    "username": username,
                    "email": format!("{username}@example.test"),
                    "password": "correct-horse-battery"
                }),
            ),
        )
        .await;
        assert_eq!(response.status(), StatusCode::CREATED);

        let response = send(
            app,
            json_request(
                "POST",
                "/api/auth/login",
                serde_json::json!({
                    "identifier": username,
                    "password": "correct-horse-battery"
                }),
            ),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);

        let login: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap())
                .unwrap();
        login["token"].as_str().unwrap().to_owned()
    }

    let token_a = register_and_login(&app, "resource_limit_a").await;
    let token_b = register_and_login(&app, "resource_limit_b").await;

    // 同一用户在 60 秒窗口内前 60 次读取正常。
    for attempt in 1..=60 {
        let response = send(
            &app,
            Request::builder()
                .uri("/api/datasets")
                .header(header::AUTHORIZATION, format!("Bearer {token_a}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(
            response.status(),
            StatusCode::OK,
            "resource read {attempt} should be allowed"
        );
    }

    // 限流按用户隔离，A 达到上限不影响 B。
    let response = send(
        &app,
        Request::builder()
            .uri("/api/datasets")
            .header(header::AUTHORIZATION, format!("Bearer {token_b}"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);

    // A 的第 61 次读取返回 429 和 Retry-After。
    let response = send(
        &app,
        Request::builder()
            .uri("/api/datasets")
            .header(header::AUTHORIZATION, format!("Bearer {token_a}"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
    assert!(response.headers().get(header::RETRY_AFTER).is_some());
}


#[sqlx::test(migrations = "./migrations")]
async fn resource_creation_is_rate_limited_per_user(pool: PgPool) {
    let app = test_app(pool);

    async fn register_and_login(app: &axum::Router, username: &str) -> String {
        let response = send(
            app,
            json_request(
                "POST",
                "/api/auth/register",
                serde_json::json!({
                    "username": username,
                    "email": format!("{username}@example.test"),
                    "password": "correct-horse-battery"
                }),
            ),
        )
        .await;
        assert_eq!(response.status(), StatusCode::CREATED);

        let response = send(
            app,
            json_request(
                "POST",
                "/api/auth/login",
                serde_json::json!({
                    "identifier": username,
                    "password": "correct-horse-battery"
                }),
            ),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
        let login: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap())
                .unwrap();
        login["token"].as_str().unwrap().to_owned()
    }

    let token_a = register_and_login(&app, "create_limit_user_a").await;
    let token_b = register_and_login(&app, "create_limit_user_b").await;

    // A 的前 5 次回测创建请求可进入 Handler；无效 DTO 返回 422，
    // 但仍然计入创建额度，避免通过无效请求探测绕过限流。
    for attempt in 1..=5 {
        let response = send(
            &app,
            Request::builder()
                .method("POST")
                .uri("/api/backtests")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::AUTHORIZATION, format!("Bearer {token_a}"))
                .body(Body::from("{}"))
                .unwrap(),
        )
        .await;
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY, "backtest {attempt}");
    }

    let blocked_backtest = send(
        &app,
        Request::builder()
            .method("POST")
            .uri("/api/backtests")
            .header(header::CONTENT_TYPE, "application/json")
            .header(header::AUTHORIZATION, format!("Bearer {token_a}"))
            .body(Body::from("{}"))
            .unwrap(),
    )
    .await;
    assert_eq!(blocked_backtest.status(), StatusCode::TOO_MANY_REQUESTS);
    assert!(blocked_backtest.headers().get(header::RETRY_AFTER).is_some());

    // A 达到回测创建上限不影响 B；B 的请求仍可进入 Handler。
    let allowed_backtest_b = send(
        &app,
        Request::builder()
            .method("POST")
            .uri("/api/backtests")
            .header(header::CONTENT_TYPE, "application/json")
            .header(header::AUTHORIZATION, format!("Bearer {token_b}"))
            .body(Body::from("{}"))
            .unwrap(),
    )
    .await;
    assert_eq!(allowed_backtest_b.status(), StatusCode::UNPROCESSABLE_ENTITY);

    // 数据集创建使用独立额度，同样为每用户每分钟 5 次。
    for attempt in 1..=5 {
        let response = send(
            &app,
            Request::builder()
                .method("POST")
                .uri("/api/datasets")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::AUTHORIZATION, format!("Bearer {token_a}"))
                .body(Body::from("{}"))
                .unwrap(),
        )
        .await;
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY, "dataset {attempt}");
    }

    let blocked_dataset = send(
        &app,
        Request::builder()
            .method("POST")
            .uri("/api/datasets")
            .header(header::CONTENT_TYPE, "application/json")
            .header(header::AUTHORIZATION, format!("Bearer {token_a}"))
            .body(Body::from("{}"))
            .unwrap(),
    )
    .await;
    assert_eq!(blocked_dataset.status(), StatusCode::TOO_MANY_REQUESTS);
    assert!(blocked_dataset.headers().get(header::RETRY_AFTER).is_some());

    let allowed_dataset_b = send(
        &app,
        Request::builder()
            .method("POST")
            .uri("/api/datasets")
            .header(header::CONTENT_TYPE, "application/json")
            .header(header::AUTHORIZATION, format!("Bearer {token_b}"))
            .body(Body::from("{}"))
            .unwrap(),
    )
    .await;
    assert_eq!(allowed_dataset_b.status(), StatusCode::UNPROCESSABLE_ENTITY);
}
