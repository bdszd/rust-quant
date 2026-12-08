pub mod analytics;

pub use analytics::{BenchmarkSnapshot, PortfolioPerformanceMetrics};
pub mod data;
pub mod engine;
pub mod execution;
pub mod indicators;
pub mod portfolio;
pub mod strategy;

pub use data::{Bar, DataLoadError, MultiAssetData, load_data, load_multi_asset_data};
pub use engine::{
    BacktestConfig, BacktestResult, PortfolioBacktestResult, run, run_portfolio,
    run_with_indicators,
};
pub use execution::{ExecutionMode, Trade};
pub use portfolio::{
    AssetPosition, AssetPositionSnapshot, MultiAssetPortfolio, MultiAssetSnapshot,
    PortfolioSnapshot,
};
pub use strategy::{
    AtrBreakoutStrategy, BollingerReentryStrategy, BuyAndHoldStrategy, DonchianBreakoutStrategy,
    FixedWeightStrategy, IndicatorStrategy, KdjCrossStrategy, PortfolioStrategy,
    RocMomentumStrategy, RsiReversalStrategy, Signal, EmaCrossStrategy, MacdCrossStrategy,
    SmaCrossStrategy, Strategy, TargetWeight,
};

pub use trading_core::Side;
