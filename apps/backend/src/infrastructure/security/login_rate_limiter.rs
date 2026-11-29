use std::{
    net::IpAddr,
    sync::atomic::{AtomicU64, Ordering},
};

use sha2::{Digest, Sha256};
use sqlx::PgPool;

const WINDOW_MINUTES: i64 = 15;
const MAX_REGISTRATION_ATTEMPTS_PER_WINDOW: i32 = 10;
const RESOURCE_READ_WINDOW_SECONDS: i32 = 60;
const MAX_RESOURCE_READS_PER_WINDOW: i32 = 60;
const RESOURCE_CREATE_WINDOW_SECONDS: i32 = 60;
const MAX_BACKTEST_CREATES_PER_WINDOW: i32 = 5;
const MAX_DATASET_CREATES_PER_WINDOW: i32 = 5;
static CLEANUP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// 基于 PostgreSQL 的登录频率限制器。
///
/// 计数保存在数据库中，因此多个 Backend 实例共享同一份限制状态。
#[derive(Debug, Clone)]
pub struct LoginRateLimiter {
    pool: PgPool,
}

impl LoginRateLimiter {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// 预占一次登录尝试。返回 Some(秒数) 表示当前请求应被限流。
    pub async fn check_and_record(
        &self,
        identifier: &str,
        client_ip: IpAddr,
    ) -> Result<Option<u64>, sqlx::Error> {
        let identifier_key = digest_key("identifier", &identifier.trim().to_lowercase());
        let ip_key = digest_key("ip", &client_ip.to_string());

        for (key, max_attempts) in [(identifier_key, 10), (ip_key, 60)] {
            let (attempts, retry_after): (i32, i64) = sqlx::query_as(
                r#"
                INSERT INTO login_rate_limits (bucket_key, window_started_at, attempts)
                VALUES ($1, clock_timestamp(), 1)
                ON CONFLICT (bucket_key) DO UPDATE
                SET
                    window_started_at = CASE
                        WHEN login_rate_limits.window_started_at
                            <= clock_timestamp() - make_interval(mins => $2)
                        THEN clock_timestamp()
                        ELSE login_rate_limits.window_started_at
                    END,
                    attempts = CASE
                        WHEN login_rate_limits.window_started_at
                            <= clock_timestamp() - make_interval(mins => $2)
                        THEN 1
                        ELSE login_rate_limits.attempts + 1
                    END
                RETURNING
                    attempts,
                    GREATEST(
                        1,
                        CEIL(EXTRACT(EPOCH FROM (
                            window_started_at + make_interval(mins => $2) - clock_timestamp()
                        )))
                    )::BIGINT
                "#,
            )
            .bind(&key)
            .bind(WINDOW_MINUTES as i32)
            .fetch_one(&self.pool)
            .await?;

            if attempts > max_attempts {
                return Ok(Some(retry_after.max(1) as u64));
            }
        }

        if CLEANUP_COUNTER
            .fetch_add(1, Ordering::Relaxed)
            .is_multiple_of(100)
        {
            sqlx::query(
                "DELETE FROM login_rate_limits WHERE window_started_at < clock_timestamp() - INTERVAL '1 day'",
            )
            .execute(&self.pool)
            .await?;
        }

        Ok(None)
    }

    /// 检查同一来源 IP 的注册频率。
    ///
    /// 注册不依赖账号是否存在，因此只按来源 IP 计数；计数与登录限制共用
    /// PostgreSQL 表，在多个 Backend 实例之间保持一致。
    pub async fn check_registration_ip(
        &self,
        client_ip: IpAddr,
    ) -> Result<Option<u64>, sqlx::Error> {
        let key = digest_key("registration-ip", &client_ip.to_string());
        let (attempts, retry_after): (i32, i64) = sqlx::query_as(
            r#"
            INSERT INTO login_rate_limits (bucket_key, window_started_at, attempts)
            VALUES ($1, clock_timestamp(), 1)
            ON CONFLICT (bucket_key) DO UPDATE
            SET
                window_started_at = CASE
                    WHEN login_rate_limits.window_started_at
                        <= clock_timestamp() - make_interval(mins => $2)
                    THEN clock_timestamp()
                    ELSE login_rate_limits.window_started_at
                END,
                attempts = CASE
                    WHEN login_rate_limits.window_started_at
                        <= clock_timestamp() - make_interval(mins => $2)
                    THEN 1
                    ELSE login_rate_limits.attempts + 1
                END
            RETURNING
                attempts,
                GREATEST(
                    1,
                    CEIL(EXTRACT(EPOCH FROM (
                        window_started_at + make_interval(mins => $2) - clock_timestamp()
                    )))
                )::BIGINT
            "#,
        )
        .bind(&key)
        .bind(WINDOW_MINUTES as i32)
        .fetch_one(&self.pool)
        .await?;

        if CLEANUP_COUNTER
            .fetch_add(1, Ordering::Relaxed)
            .is_multiple_of(100)
        {
            sqlx::query(
                "DELETE FROM login_rate_limits WHERE window_started_at < clock_timestamp() - INTERVAL '1 day'",
            )
            .execute(&self.pool)
            .await?;
        }

        if attempts > MAX_REGISTRATION_ATTEMPTS_PER_WINDOW {
            return Ok(Some(retry_after.max(1) as u64));
        }

        Ok(None)
    }

    /// 对已登录用户的资源读取进行限流。
    ///
    /// 所有资源读取共用用户级计数：每 60 秒最多 60 次。
    /// 计数复用 PostgreSQL 中现有的 login_rate_limits 表，
    /// 因此多个 Backend 实例共享额度，不需要新增表或迁移。
    pub async fn check_resource_read(
        &self,
        user_id: uuid::Uuid,
    ) -> Result<Option<u64>, sqlx::Error> {
        let key = digest_key("resource-read", &user_id.to_string());
        let (attempts, retry_after): (i32, i64) = sqlx::query_as(
            r#"
            INSERT INTO login_rate_limits (bucket_key, window_started_at, attempts)
            VALUES ($1, clock_timestamp(), 1)
            ON CONFLICT (bucket_key) DO UPDATE
            SET
                window_started_at = CASE
                    WHEN login_rate_limits.window_started_at
                        <= clock_timestamp() - make_interval(secs => $2)
                    THEN clock_timestamp()
                    ELSE login_rate_limits.window_started_at
                END,
                attempts = CASE
                    WHEN login_rate_limits.window_started_at
                        <= clock_timestamp() - make_interval(secs => $2)
                    THEN 1
                    ELSE login_rate_limits.attempts + 1
                END
            RETURNING
                attempts,
                GREATEST(
                    1,
                    CEIL(EXTRACT(EPOCH FROM (
                        window_started_at + make_interval(secs => $2) - clock_timestamp()
                    )))
                )::BIGINT
            "#,
        )
        .bind(&key)
        .bind(RESOURCE_READ_WINDOW_SECONDS)
        .fetch_one(&self.pool)
        .await?;

        if CLEANUP_COUNTER
            .fetch_add(1, Ordering::Relaxed)
            .is_multiple_of(100)
        {
            sqlx::query(
                "DELETE FROM login_rate_limits WHERE window_started_at < clock_timestamp() - INTERVAL '1 day'",
            )
            .execute(&self.pool)
            .await?;
        }

        if attempts > MAX_RESOURCE_READS_PER_WINDOW {
            return Ok(Some(retry_after.max(1) as u64));
        }

        Ok(None)
    }

    /// 每个用户每 60 秒最多创建 5 个回测任务。
    pub async fn check_backtest_create(
        &self,
        user_id: uuid::Uuid,
    ) -> Result<Option<u64>, sqlx::Error> {
        self.check_user_action(
            user_id,
            "backtest-create",
            MAX_BACKTEST_CREATES_PER_WINDOW,
        )
        .await
    }

    /// 每个用户每 60 秒最多创建 5 个数据集记录。
    pub async fn check_dataset_create(
        &self,
        user_id: uuid::Uuid,
    ) -> Result<Option<u64>, sqlx::Error> {
        self.check_user_action(
            user_id,
            "dataset-create",
            MAX_DATASET_CREATES_PER_WINDOW,
        )
        .await
    }

    async fn check_user_action(
        &self,
        user_id: uuid::Uuid,
        action: &str,
        max_attempts: i32,
    ) -> Result<Option<u64>, sqlx::Error> {
        let key = digest_key(action, &user_id.to_string());
        let (attempts, retry_after): (i32, i64) = sqlx::query_as(
            r#"
            INSERT INTO login_rate_limits (bucket_key, window_started_at, attempts)
            VALUES ($1, clock_timestamp(), 1)
            ON CONFLICT (bucket_key) DO UPDATE
            SET
                window_started_at = CASE
                    WHEN login_rate_limits.window_started_at
                        <= clock_timestamp() - make_interval(secs => $2)
                    THEN clock_timestamp()
                    ELSE login_rate_limits.window_started_at
                END,
                attempts = CASE
                    WHEN login_rate_limits.window_started_at
                        <= clock_timestamp() - make_interval(secs => $2)
                    THEN 1
                    ELSE login_rate_limits.attempts + 1
                END
            RETURNING
                attempts,
                GREATEST(
                    1,
                    CEIL(EXTRACT(EPOCH FROM (
                        window_started_at + make_interval(secs => $2) - clock_timestamp()
                    )))
                )::BIGINT
            "#,
        )
        .bind(&key)
        .bind(RESOURCE_CREATE_WINDOW_SECONDS)
        .fetch_one(&self.pool)
        .await?;

        if CLEANUP_COUNTER
            .fetch_add(1, Ordering::Relaxed)
            .is_multiple_of(100)
        {
            sqlx::query(
                "DELETE FROM login_rate_limits WHERE window_started_at < clock_timestamp() - INTERVAL '1 day'",
            )
            .execute(&self.pool)
            .await?;
        }

        if attempts > max_attempts {
            return Ok(Some(retry_after.max(1) as u64));
        }

        Ok(None)
    }

    /// 登录成功后只清除该账号的尝试计数。
    ///
    /// IP 计数故意不清除：它限制的是同一来源在整个时间窗口内的总登录尝试数，
    /// 如果每次成功登录都重置 IP 计数，攻击者就能通过登录自己的账号反复刷新额度，
    /// 再继续尝试其他账号的密码。IP 计数会在 15 分钟窗口结束后自然重置。
    pub async fn reset(&self, identifier: &str) -> Result<(), sqlx::Error> {
        let identifier_key = digest_key("identifier", &identifier.trim().to_lowercase());
        sqlx::query("DELETE FROM login_rate_limits WHERE bucket_key = $1")
            .bind(identifier_key)
            .execute(&self.pool)
            .await?;

        Ok(())
    }
}

fn digest_key(kind: &str, value: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(kind.as_bytes());
    hasher.update([0]);
    hasher.update(value.as_bytes());
    format!("{:x}", hasher.finalize())
}
