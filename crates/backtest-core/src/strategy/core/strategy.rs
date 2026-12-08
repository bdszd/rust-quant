use crate::data::Bar;

use super::Signal;

/// 逐 K 线策略接口。
///
/// 回测引擎在每根 K 线收盘后调用该方法，生成供后续交易时点执行的信号。
pub trait Strategy {
    fn on_bar(&mut self, bar: &Bar) -> Signal;
}
