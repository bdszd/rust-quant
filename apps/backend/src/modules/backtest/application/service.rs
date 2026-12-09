use std::sync::Arc;
use uuid::Uuid;

use market_data::MarketDataRepository;

use crate::modules::backtest::domain::{
    BacktestJob, BacktestJobConfig, BacktestTask, StrategyConfig, TaskStatus,
};

use super::{
    commands::CreateBacktestCommand, error::BacktestApplicationError, ports::BacktestRepository,
    queries::BacktestTaskView,
};

/// 组织回测任务用例。
///
/// Handler 和 Worker 都通过应用层完成业务操作；
/// 该服务本身不依赖 Axum、SQLx 或 RabbitMQ。
pub struct BacktestApplicationService {
    repository: Arc<dyn BacktestRepository>,
    datasets: Arc<dyn MarketDataRepository>,
}

impl BacktestApplicationService {
    pub fn new(
        repository: Arc<dyn BacktestRepository>,
        datasets: Arc<dyn MarketDataRepository>,
    ) -> Self {
        Self {
            repository,
            datasets,
        }
    }

    pub async fn create_task(
        &self,
        command: CreateBacktestCommand,
    ) -> Result<BacktestTask, BacktestApplicationError> {
        validate_config(&command.config).map_err(BacktestApplicationError::InvalidConfig)?;

        let user_id = command.user_id.map(|user_id| user_id.to_string());
        let dataset_accessible = self
            .datasets
            .dataset_accessible_to(&command.config.dataset, user_id.as_deref())
            .await
            .map_err(|error| BacktestApplicationError::DatasetCatalog(error.to_string()))?;
        if !dataset_accessible {
            return Err(BacktestApplicationError::DatasetNotAccessible(
                command.config.dataset.clone(),
            ));
        }

        let task = BacktestTask {
            id: Uuid::new_v4(),
            user_id: command.user_id,
            status: TaskStatus::Queued,
        };

        let job = BacktestJob {
            id: Uuid::new_v4(),
            task_id: task.id,
            config: command.config,
        };

        self.repository
            .create_task(&task, &job)
            .await
            .map_err(BacktestApplicationError::Repository)?;
        Ok(task)
    }

    pub async fn get_task(
        &self,
        task_id: Uuid,
        user_id: Uuid,
    ) -> Result<Option<BacktestTaskView>, BacktestApplicationError> {
        self.repository
            .find_task(task_id, user_id)
            .await
            .map_err(BacktestApplicationError::Repository)
    }

    pub async fn list_tasks(
        &self,
        user_id: Uuid,
        limit: i64,
    ) -> Result<Vec<BacktestTaskView>, BacktestApplicationError> {
        self.repository
            .list_tasks(user_id, limit.clamp(1, 100))
            .await
            .map_err(BacktestApplicationError::Repository)
    }
}

fn validate_config(config: &BacktestJobConfig) -> Result<(), String> {
    uuid::Uuid::parse_str(&config.dataset)
        .map_err(|_| "dataset_id 必须是有效的 UUID".to_string())?;

    if config.symbols.len() != 1 {
        return Err("当前回测执行器每次只支持一个标的".to_string());
    }
    for symbol in &config.symbols {
        market_data::Symbol::new(symbol.clone())
            .map_err(|error| format!("标的代码无效：{error}"))?;
    }
    let start = market_data::normalize::normalize_date(&config.start_date)?;
    let end = market_data::normalize::normalize_date(&config.end_date)?;
    if start > end {
        return Err("start_date 不能晚于 end_date".to_string());
    }

    if !config.initial_cash.is_finite() || config.initial_cash <= 0.0 {
        return Err("初始资金必须是有限的正数".to_string());
    }
    if !config.commission_rate.is_finite() || !(0.0..1.0).contains(&config.commission_rate) {
        return Err("手续费率必须大于等于 0 且小于 1".to_string());
    }
    if !config.slippage_rate.is_finite() || !(0.0..1.0).contains(&config.slippage_rate) {
        return Err("滑点率必须大于等于 0 且小于 1".to_string());
    }
    if config.lot_size == 0 {
        return Err("每手股数必须大于 0".to_string());
    }
    if !config.stamp_duty_rate.is_finite() || !(0.0..1.0).contains(&config.stamp_duty_rate) {
        return Err("印花税率必须大于等于 0 且小于 1".to_string());
    }
    if !config.min_commission.is_finite() || config.min_commission < 0.0 {
        return Err("最低佣金必须是有限的非负数".to_string());
    }

    match &config.strategy {
        StrategyConfig::SmaCross {
            short_window,
            long_window,
        } => {
            if *short_window == 0 {
                return Err("短期均线窗口必须大于 0".to_string());
            }
            if long_window <= short_window {
                return Err("长期均线窗口必须大于短期均线窗口".to_string());
            }
        }
        StrategyConfig::BuyAndHold => {}
        StrategyConfig::RsiReversal {
            period,
            oversold,
            overbought,
        }
        | StrategyConfig::KdjCross {
            period,
            oversold,
            overbought,
        } => {
            if *period == 0 {
                return Err("指标周期必须大于 0".to_string());
            }
            if !oversold.is_finite() || !(0.0..100.0).contains(oversold) {
                return Err("超卖阈值必须位于 [0, 100) 范围内".to_string());
            }
            if !overbought.is_finite() || !(0.0..=100.0).contains(overbought) {
                return Err("超买阈值必须位于 [0, 100] 范围内".to_string());
            }
            if oversold >= overbought {
                return Err("超卖阈值必须低于超买阈值".to_string());
            }
        }
        StrategyConfig::BollingerReentry { window, multiplier } => {
            if *window == 0 {
                return Err("布林带窗口必须大于 0".to_string());
            }
            if !multiplier.is_finite() || *multiplier <= 0.0 {
                return Err("布林带标准差倍数必须是有限的正数".to_string());
            }
        }
        StrategyConfig::AtrBreakout { period, multiplier } => {
            if *period == 0 {
                return Err("ATR 周期必须大于 0".to_string());
            }
            if !multiplier.is_finite() || *multiplier <= 0.0 {
                return Err("ATR 突破倍数必须是有限的正数".to_string());
            }
        }
        StrategyConfig::RocMomentum { period } => {
            if *period == 0 {
                return Err("ROC 周期必须大于 0".to_string());
            }
        }
        StrategyConfig::DonchianBreakout { window } => {
            if *window == 0 {
                return Err("Donchian 窗口必须大于 0".to_string());
            }
        }
    }

    Ok(())
}
