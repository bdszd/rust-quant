//! 趋势跟踪类策略。

mod donchian_breakout;
mod ema_cross;
mod macd_cross;

pub use super::sma_cross::SmaCrossStrategy;
pub use donchian_breakout::DonchianBreakoutStrategy;
pub use ema_cross::EmaCrossStrategy;
pub use macd_cross::MacdCrossStrategy;
