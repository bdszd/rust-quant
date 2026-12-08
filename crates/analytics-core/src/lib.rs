//! 独立的绩效分析核心。
//!
//! 本 crate 只接收明确的数据结构并执行确定性计算；不依赖回测引擎、交易账户、
//! 数据库、网络服务或 AI 服务。所有计算口径通过 AnalysisConfig 显式给出。

mod error;
mod metrics;
mod model;

pub use error::AnalysisError;
pub use metrics::analyze;
pub use model::{
    AnalysisConfig, AnalysisInput, BenchmarkInput, EquityPoint, PerformanceReport,
    ReturnMetrics, RiskMetrics, TradeMetrics, TradeRecord,
};
