use crate::{
    data::Bar,
    indicators::{IndicatorRequest, IndicatorView},
};

use super::super::core::{IndicatorStrategy, Signal};

/// RSI 超买超卖反转策略。
///
/// RSI 从超卖区间向上穿出时买入；从超买区间向下穿出时卖出。
pub struct RsiReversalStrategy {
    period: usize,
    oversold: f64,
    overbought: f64,
}

impl RsiReversalStrategy {
    pub fn new(period: usize, oversold: f64, overbought: f64) -> Self {
        assert!(period > 0, "RSI 周期必须大于 0");
        assert!(
            oversold.is_finite() && (0.0..100.0).contains(&oversold),
            "RSI 超卖阈值必须位于 [0, 100) 范围内"
        );
        assert!(
            overbought.is_finite() && (0.0..=100.0).contains(&overbought),
            "RSI 超买阈值必须位于 [0, 100] 范围内"
        );
        assert!(oversold < overbought, "RSI 超卖阈值必须低于超买阈值");

        Self {
            period,
            oversold,
            overbought,
        }
    }

    pub fn period(&self) -> usize {
        self.period
    }

    pub fn oversold(&self) -> f64 {
        self.oversold
    }

    pub fn overbought(&self) -> f64 {
        self.overbought
    }
}

impl IndicatorStrategy for RsiReversalStrategy {
    fn indicator_requests(&self) -> Vec<IndicatorRequest> {
        vec![IndicatorRequest::Rsi {
            period: self.period,
        }]
    }

    fn on_bar_with_indicators(
        &mut self,
        _bar: &Bar,
        _index: usize,
        indicators: &IndicatorView<'_, '_>,
    ) -> Signal {
        let request = IndicatorRequest::Rsi { period: self.period };
        let (Some(current), Some(previous)) = (
            indicators.series_value(&request, 0),
            indicators.series_value(&request, 1),
        ) else {
            return Signal::Hold;
        };

        if previous <= self.oversold && current > self.oversold {
            Signal::Buy
        } else if previous >= self.overbought && current < self.overbought {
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
    fn declares_configured_rsi_request() {
        let strategy = RsiReversalStrategy::new(14, 30.0, 70.0);
        assert_eq!(
            strategy.indicator_requests(),
            vec![IndicatorRequest::Rsi { period: 14 }]
        );
        assert_eq!(strategy.period(), 14);
        assert_eq!(strategy.oversold(), 30.0);
        assert_eq!(strategy.overbought(), 70.0);
    }

    #[test]
    #[should_panic(expected = "RSI 超卖阈值必须低于超买阈值")]
    fn rejects_reversed_thresholds() {
        RsiReversalStrategy::new(14, 75.0, 25.0);
    }
}
