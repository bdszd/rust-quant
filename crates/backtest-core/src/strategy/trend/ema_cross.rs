use crate::{
    data::Bar,
    indicators::{IndicatorRequest, IndicatorView},
};

use super::super::core::{IndicatorStrategy, Signal};

/// 双 EMA 交叉策略。
///
/// 快线上穿慢线时买入，快线下穿慢线时卖出。
/// 该策略通过批量指标接口运行，避免逐根 K 线重复计算 EMA。
pub struct EmaCrossStrategy {
    fast_window: usize,
    slow_window: usize,
}

impl EmaCrossStrategy {
    pub fn new(fast_window: usize, slow_window: usize) -> Self {
        assert!(fast_window > 0, "快速 EMA 周期必须大于 0");
        assert!(
            slow_window > fast_window,
            "慢速 EMA 周期必须大于快速 EMA 周期"
        );

        Self {
            fast_window,
            slow_window,
        }
    }

    pub fn fast_window(&self) -> usize {
        self.fast_window
    }

    pub fn slow_window(&self) -> usize {
        self.slow_window
    }
}

impl IndicatorStrategy for EmaCrossStrategy {
    fn indicator_requests(&self) -> Vec<IndicatorRequest> {
        vec![
            IndicatorRequest::Ema {
                window: self.fast_window,
            },
            IndicatorRequest::Ema {
                window: self.slow_window,
            },
        ]
    }

    fn on_bar_with_indicators(
        &mut self,
        _bar: &Bar,
        _index: usize,
        indicators: &IndicatorView<'_, '_>,
    ) -> Signal {
        let fast_request = IndicatorRequest::Ema {
            window: self.fast_window,
        };
        let slow_request = IndicatorRequest::Ema {
            window: self.slow_window,
        };

        let (
            Some(fast_now),
            Some(slow_now),
            Some(fast_previous),
            Some(slow_previous),
        ) = (
            indicators.series_value(&fast_request, 0),
            indicators.series_value(&slow_request, 0),
            indicators.series_value(&fast_request, 1),
            indicators.series_value(&slow_request, 1),
        )
        else {
            // 任一指标仍处于预热期时，不产生交易信号。
            return Signal::Hold;
        };

        if fast_previous <= slow_previous && fast_now > slow_now {
            Signal::Buy
        } else if fast_previous >= slow_previous && fast_now < slow_now {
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
    fn declares_fast_and_slow_ema_requests() {
        let strategy = EmaCrossStrategy::new(5, 20);

        assert_eq!(
            strategy.indicator_requests(),
            vec![
                IndicatorRequest::Ema { window: 5 },
                IndicatorRequest::Ema { window: 20 },
            ]
        );
    }

    #[test]
    fn exposes_configured_windows() {
        let strategy = EmaCrossStrategy::new(8, 21);

        assert_eq!(strategy.fast_window(), 8);
        assert_eq!(strategy.slow_window(), 21);
    }

    #[test]
    #[should_panic(expected = "快速 EMA 周期必须大于 0")]
    fn rejects_zero_fast_window() {
        EmaCrossStrategy::new(0, 20);
    }

    #[test]
    #[should_panic(expected = "慢速 EMA 周期必须大于快速 EMA 周期")]
    fn rejects_slow_window_not_greater_than_fast_window() {
        EmaCrossStrategy::new(20, 20);
    }
}
