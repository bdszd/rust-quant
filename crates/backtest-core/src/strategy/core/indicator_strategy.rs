use crate::{
    data::Bar,
    indicators::{IndicatorRequest, IndicatorView},
};

use super::Signal;

/// 批量指标策略接口。
///
/// 回测开始前声明所需指标；引擎完成批量计算后，
/// 在每根 K 线上通过受限视图读取当前或历史指标值。
pub trait IndicatorStrategy {
    fn indicator_requests(&self) -> Vec<IndicatorRequest>;

    fn on_bar_with_indicators(
        &mut self,
        bar: &Bar,
        index: usize,
        indicators: &IndicatorView<'_, '_>,
    ) -> Signal;
}
