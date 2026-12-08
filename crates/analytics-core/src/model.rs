use serde::{Deserialize, Serialize};

/// 绩效计算口径。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AnalysisConfig {
    /// 每年用于年化的周期数，常见日频口径为 252。
    pub periods_per_year: f64,
    /// 每周期无风险收益率。Sharpe 使用该值扣减周期收益。
    pub risk_free_rate_per_period: f64,
    /// Sortino 的每周期最低可接受收益率。
    pub target_return_per_period: f64,
}

impl Default for AnalysisConfig {
    fn default() -> Self {
        Self {
            periods_per_year: 252.0,
            risk_free_rate_per_period: 0.0,
            target_return_per_period: 0.0,
        }
    }
}

impl AnalysisConfig {
    pub fn validate(&self) -> Result<(), crate::AnalysisError> {
        if !self.periods_per_year.is_finite() || self.periods_per_year <= 0.0 {
            return Err(crate::AnalysisError::InvalidConfig(
                "periods_per_year 必须是有限正数",
            ));
        }
        if !self.risk_free_rate_per_period.is_finite() {
            return Err(crate::AnalysisError::InvalidConfig(
                "risk_free_rate_per_period 必须是有限数",
            ));
        }
        if !self.target_return_per_period.is_finite() {
            return Err(crate::AnalysisError::InvalidConfig(
                "target_return_per_period 必须是有限数",
            ));
        }
        Ok(())
    }
}

/// 某个分析周期结束时的账户权益。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EquityPoint {
    pub date: String,
    pub equity: f64,
}

/// 基准序列。初始值独立于组合初始权益，避免隐含要求两者使用同一金额单位。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BenchmarkInput {
    pub initial_value: f64,
    pub equity_curve: Vec<EquityPoint>,
}

/// 一笔已经完成的交易周期。部分成交不应单独作为 TradeRecord。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TradeRecord {
    pub symbol: String,
    pub entry_date: String,
    pub exit_date: String,
    pub entry_fill_count: usize,
    pub exit_fill_count: usize,
    pub total_buy_quantity: u64,
    pub total_sell_quantity: u64,
    pub total_buy_value: f64,
    pub total_sell_value: f64,
    pub total_fees: f64,
    /// 已扣除本交易周期全部手续费的已实现盈亏。
    pub realized_pnl: f64,
}

/// 独立分析所需的输入，不绑定任何上游模块。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnalysisInput {
    pub initial_equity: f64,
    pub equity_curve: Vec<EquityPoint>,
    pub completed_trades: Vec<TradeRecord>,
    pub benchmark: Option<BenchmarkInput>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ReturnMetrics {
    pub final_equity: f64,
    pub total_return: f64,
    pub annualized_return: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RiskMetrics {
    pub max_drawdown: f64,
    pub annualized_volatility: f64,
    pub sharpe_ratio: Option<f64>,
    pub sortino_ratio: Option<f64>,
    pub calmar_ratio: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TradeMetrics {
    pub completed_trade_count: usize,
    pub winning_trade_count: usize,
    pub losing_trade_count: usize,
    pub breakeven_trade_count: usize,
    /// 胜率分母只包含盈利和亏损交易，保本交易不计入胜负样本。
    pub win_rate: Option<f64>,
    pub average_profit: Option<f64>,
    pub average_loss: Option<f64>,
    /// 总盈利金额 / 总亏损绝对金额；没有亏损交易时为 None。
    pub profit_factor: Option<f64>,
    /// 每笔已完成交易的平均已实现盈亏，保本交易计入分母。
    pub expectancy: Option<f64>,
    pub total_realized_pnl: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PerformanceReport {
    pub config: AnalysisConfig,
    pub returns: ReturnMetrics,
    pub risk: RiskMetrics,
    pub trades: TradeMetrics,
    /// 每个权益点对应一个周期收益；第一个点以 initial_equity 为前值。
    pub periodic_returns: Vec<f64>,
    /// 每个权益点对应一个从历史峰值计算的回撤比例。
    pub drawdown_curve: Vec<f64>,
    pub benchmark_return: Option<f64>,
    /// 主体收益减去基准收益。
    pub excess_return: Option<f64>,
}
