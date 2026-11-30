use crate::{
    data::Bar,
    indicators::{IndicatorRequest, IndicatorView, MacdLine},
};

use super::super::core::{IndicatorStrategy, Signal};

/// MACD 金叉/死叉策略。
///
/// DIF 从下向上穿越 DEA 时买入；DIF 从上向下穿越 DEA 时卖出。
/// 指标在回测开始前批量计算，策略只读取当前及历史位置。
pub struct MacdCrossStrategy {
    fast_period: usize,
    slow_period: usize,
    signal_period: usize,
}

impl MacdCrossStrategy {
    pub fn new(fast_period: usize, slow_period: usize, signal_period: usize) -> Self {
        assert!(fast_period > 0, "MACD 快线周期必须大于 0");
        assert!(slow_period > fast_period, "MACD 慢线周期必须大于快线周期");
        assert!(signal_period > 0, "MACD 信号线周期必须大于 0");

        Self {
            fast_period,
            slow_period,
            signal_period,
        }
    }

    pub fn fast_period(&self) -> usize {
        self.fast_period
    }

    pub fn slow_period(&self) -> usize {
        self.slow_period
    }

    pub fn signal_period(&self) -> usize {
        self.signal_period
    }
}

impl IndicatorStrategy for MacdCrossStrategy {
    fn indicator_requests(&self) -> Vec<IndicatorRequest> {
        vec![IndicatorRequest::Macd {
            fast_period: self.fast_period,
            slow_period: self.slow_period,
            signal_period: self.signal_period,
        }]
    }

    fn on_bar_with_indicators(
        &mut self,
        _bar: &Bar,
        _index: usize,
        indicators: &IndicatorView<'_, '_>,
    ) -> Signal {
        let request = IndicatorRequest::Macd {
            fast_period: self.fast_period,
            slow_period: self.slow_period,
            signal_period: self.signal_period,
        };

        let (Some(dif_now), Some(dea_now), Some(dif_previous), Some(dea_previous)) = (
            indicators.macd_value(&request, MacdLine::Dif, 0),
            indicators.macd_value(&request, MacdLine::Dea, 0),
            indicators.macd_value(&request, MacdLine::Dif, 1),
            indicators.macd_value(&request, MacdLine::Dea, 1),
        ) else {
            // DIF 或 DEA 尚处于预热期，不产生交易信号。
            return Signal::Hold;
        };

        if dif_previous <= dea_previous && dif_now > dea_now {
            Signal::Buy
        } else if dif_previous >= dea_previous && dif_now < dea_now {
            Signal::Sell
        } else {
            Signal::Hold
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn declares_one_macd_request_with_configured_parameters() {
        let strategy = MacdCrossStrategy::new(12, 26, 9);

        assert_eq!(
            strategy.indicator_requests(),
            vec![IndicatorRequest::Macd {
                fast_period: 12,
                slow_period: 26,
                signal_period: 9,
            }]
        );
    }

    #[test]
    fn exposes_configured_periods() {
        let strategy = MacdCrossStrategy::new(8, 21, 5);

        assert_eq!(strategy.fast_period(), 8);
        assert_eq!(strategy.slow_period(), 21);
        assert_eq!(strategy.signal_period(), 5);
    }

    #[test]
    #[should_panic(expected = "MACD 快线周期必须大于 0")]
    fn rejects_zero_fast_period() {
        MacdCrossStrategy::new(0, 26, 9);
    }

    #[test]
    #[should_panic(expected = "MACD 慢线周期必须大于快线周期")]
    fn rejects_invalid_period_order() {
        MacdCrossStrategy::new(26, 12, 9);
    }

    #[test]
    #[should_panic(expected = "MACD 信号线周期必须大于 0")]
    fn rejects_zero_signal_period() {
        MacdCrossStrategy::new(12, 26, 0);
    }
}
