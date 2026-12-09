use crate::{
    data::Bar,
    indicators::{IndicatorRequest, IndicatorView},
};

use super::super::core::{IndicatorStrategy, Signal};

/// 布林带回归策略。
///
/// 收盘价从下轨下方重新回到下轨上方时买入；
/// 收盘价从上轨上方重新回到上轨下方时卖出。
pub struct BollingerReentryStrategy {
    window: usize,
    multiplier: f64,
    previous_close: Option<f64>,
}

impl BollingerReentryStrategy {
    pub fn new(window: usize, multiplier: f64) -> Self {
        assert!(window > 0, "布林带窗口必须大于 0");
        assert!(
            multiplier.is_finite() && multiplier > 0.0,
            "布林带标准差倍数必须是有限的正数"
        );

        Self {
            window,
            multiplier,
            previous_close: None,
        }
    }

    pub fn window(&self) -> usize {
        self.window
    }

    pub fn multiplier(&self) -> f64 {
        self.multiplier
    }
}

impl IndicatorStrategy for BollingerReentryStrategy {
    fn indicator_requests(&self) -> Vec<IndicatorRequest> {
        vec![IndicatorRequest::Bollinger {
            window: self.window,
            multiplier: self.multiplier,
        }]
    }

    fn on_bar_with_indicators(
        &mut self,
        bar: &Bar,
        _index: usize,
        indicators: &IndicatorView<'_, '_>,
    ) -> Signal {
        let request = IndicatorRequest::Bollinger {
            window: self.window,
            multiplier: self.multiplier,
        };

        let previous_close = self.previous_close.replace(bar.close);
        let (
            Some(previous_close),
            Some(lower_now),
            Some(upper_now),
            Some(lower_previous),
            Some(upper_previous),
        ) = (
            previous_close,
            indicators.bollinger_lower_value(&request, 0),
            indicators.bollinger_upper_value(&request, 0),
            indicators.bollinger_lower_value(&request, 1),
            indicators.bollinger_upper_value(&request, 1),
        ) else {
            return Signal::Hold;
        };

        if previous_close <= lower_previous && bar.close > lower_now {
            Signal::Buy
        } else if previous_close >= upper_previous && bar.close < upper_now {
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
    fn declares_configured_bollinger_request() {
        let strategy = BollingerReentryStrategy::new(20, 2.0);
        assert_eq!(
            strategy.indicator_requests(),
            vec![IndicatorRequest::Bollinger {
                window: 20,
                multiplier: 2.0,
            }]
        );
        assert_eq!(strategy.window(), 20);
        assert_eq!(strategy.multiplier(), 2.0);
    }

    #[test]
    #[should_panic(expected = "布林带窗口必须大于 0")]
    fn rejects_zero_window() {
        BollingerReentryStrategy::new(0, 2.0);
    }
}
