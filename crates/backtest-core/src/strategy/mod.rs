pub mod baseline;
pub mod core;
pub mod mean_reversion;
pub mod momentum;
pub mod portfolio;
pub mod trend;
pub mod volatility;
pub mod volume;

mod buy_and_hold;
mod sma_cross;

// 新模块化路径。
pub use core::{
    IndicatorStrategy,
    PortfolioStrategy,
    Signal,
    Strategy,
    TargetWeight,
};

// 按策略类别导出。
pub use baseline::BuyAndHoldStrategy;
pub use portfolio::FixedWeightStrategy;
pub use trend::{
    DonchianBreakoutStrategy, EmaCrossStrategy, MacdCrossStrategy, SmaCrossStrategy,
};

// 兼容原有调用路径，避免现有用户代码立即失效。
pub use mean_reversion::BollingerReentryStrategy;
pub use momentum::{KdjCrossStrategy, RocMomentumStrategy, RsiReversalStrategy};
pub use volatility::AtrBreakoutStrategy;
