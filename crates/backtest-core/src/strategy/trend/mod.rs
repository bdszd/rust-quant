//! 趋势跟踪类策略。

mod ema_cross;
mod macd_cross;

pub use super::sma_cross::SmaCrossStrategy;
pub use ema_cross::EmaCrossStrategy;
pub use macd_cross::MacdCrossStrategy;
