use serde::{Deserialize, Serialize};

/// 尚未完全退出的交易周期。部分卖出、再次买入仍属于同一周期。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OpenTrade {
    pub symbol: String,
    pub entry_date: String,
    pub entry_fill_count: usize,
    pub exit_fill_count: usize,
    pub total_buy_quantity: u64,
    pub total_sell_quantity: u64,
    /// 买入成交额，不含手续费。
    pub total_buy_value: f64,
    /// 卖出成交额，不含手续费。
    pub total_sell_value: f64,
    pub total_fees: f64,
    /// 周期内已经实现的盈亏，买入手续费和卖出手续费均计入。
    pub realized_pnl: f64,
}

/// 已完全退出的交易周期：从空仓变为持仓，最终再次回到空仓。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompletedTrade {
    pub symbol: String,
    pub entry_date: String,
    pub exit_date: String,
    pub entry_fill_count: usize,
    pub exit_fill_count: usize,
    /// 周期内累计买入数量；部分卖出后再次买入时继续累计。
    pub total_buy_quantity: u64,
    /// 完全退出时应等于 total_buy_quantity。
    pub total_sell_quantity: u64,
    pub total_buy_value: f64,
    pub total_sell_value: f64,
    pub total_fees: f64,
    pub realized_pnl: f64,
}
