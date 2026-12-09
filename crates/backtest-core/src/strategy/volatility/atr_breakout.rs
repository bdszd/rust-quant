use crate::{
    data::Bar,
    indicators::{IndicatorRequest, IndicatorView},
};

use super::super::core::{IndicatorStrategy, Signal};

/// ATR 波动率突破策略。
///
/// 当前收盘价高于上一根收盘价 + 上一根 ATR × 倍数时买入；
/// 低于上一根收盘价 - 上一根 ATR × 倍数时卖出。
pub struct AtrBreakoutStrategy {
    period: usize,
    multiplier: f64,
    previous_close: Option<f64>,
}

impl AtrBreakoutStrategy {
    pub fn new(period: usize, multiplier: f64) -> Self {
        assert!(period > 0, "ATR 周期必须大于 0");
        assert!(
            multiplier.is_finite() && multiplier > 0.0,
            "ATR 突破倍数必须是有限的正数"
        );

        Self {
            period,
            multiplier,
            previous_close: None,
        }
    }

    pub fn period(&self) -> usize {
        self.period
    }

    pub fn multiplier(&self) -> f64 {
        self.multiplier
    }
}

impl IndicatorStrategy for AtrBreakoutStrategy {
    fn indicator_requests(&self) -> Vec<IndicatorRequest> {
        vec![IndicatorRequest::Atr {
            period: self.period,
        }]
    }

    fn on_bar_with_indicators(
        &mut self,
        bar: &Bar,
        _index: usize,
        indicators: &IndicatorView<'_, '_>,
    ) -> Signal {
        let previous_close = self.previous_close.replace(bar.close);
        let request = IndicatorRequest::Atr { period: self.period };

        let (Some(previous_close), Some(previous_atr)) = (
            previous_close,
            indicators.series_value(&request, 1),
        ) else {
            return Signal::Hold;
        };

        let threshold = previous_atr * self.multiplier;
        let upper = previous_close + threshold;
        let lower = previous_close - threshold;

        if !upper.is_finite() || !lower.is_finite() {
            return Signal::Hold;
        }

        if bar.close > upper {
            Signal::Buy
        } else if bar.close < lower {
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
    fn declares_configured_atr_request() {
        let strategy = AtrBreakoutStrategy::new(14, 1.5);
        assert_eq!(
            strategy.indicator_requests(),
            vec![IndicatorRequest::Atr { period: 14 }]
        );
        assert_eq!(strategy.period(), 14);
        assert_eq!(strategy.multiplier(), 1.5);
    }

    #[test]
    #[should_panic(expected = "ATR 周期必须大于 0")]
    fn rejects_zero_period() {
        AtrBreakoutStrategy::new(0, 1.5);
    }
}
