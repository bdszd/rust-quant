use std::collections::VecDeque;

use crate::data::Bar;

use super::super::core::{IndicatorStrategy, Signal};

/// KDJ 金叉/死叉策略。
///
/// RSV 使用最近 N 根 K 线的最高价和最低价计算；
/// K、D 分别按 1/3 平滑，J = 3K - 2D。
/// K 在超卖区向上穿越 D 时买入，在超买区向下穿越 D 时卖出。
pub struct KdjCrossStrategy {
    period: usize,
    oversold: f64,
    overbought: f64,
    ranges: VecDeque<(f64, f64)>,
    previous_k: Option<f64>,
    previous_d: Option<f64>,
    k: f64,
    d: f64,
}

impl KdjCrossStrategy {
    pub fn new(period: usize, oversold: f64, overbought: f64) -> Self {
        assert!(period > 0, "KDJ 周期必须大于 0");
        assert!(
            oversold.is_finite() && (0.0..100.0).contains(&oversold),
            "KDJ 超卖阈值必须位于 [0, 100) 范围内"
        );
        assert!(
            overbought.is_finite() && (0.0..=100.0).contains(&overbought),
            "KDJ 超买阈值必须位于 [0, 100] 范围内"
        );
        assert!(oversold < overbought, "KDJ 超卖阈值必须低于超买阈值");

        Self {
            period,
            oversold,
            overbought,
            ranges: VecDeque::with_capacity(period),
            previous_k: None,
            previous_d: None,
            k: 50.0,
            d: 50.0,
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

    fn reset(&mut self) {
        self.ranges.clear();
        self.previous_k = None;
        self.previous_d = None;
        self.k = 50.0;
        self.d = 50.0;
    }

    fn update(&mut self, bar: &Bar, index: usize) -> Signal {
        if index == 0 {
            self.reset();
        }

        if !bar.high.is_finite()
            || !bar.low.is_finite()
            || bar.high < bar.low
            || !bar.close.is_finite()
        {
            self.reset();
            return Signal::Hold;
        }

        self.ranges.push_back((bar.high, bar.low));
        if self.ranges.len() > self.period {
            self.ranges.pop_front();
        }
        if self.ranges.len() < self.period {
            return Signal::Hold;
        }

        let highest = self.ranges.iter().map(|(high, _)| *high).fold(f64::NEG_INFINITY, f64::max);
        let lowest = self.ranges.iter().map(|(_, low)| *low).fold(f64::INFINITY, f64::min);
        let range = highest - lowest;
        let rsv = if range.abs() <= f64::EPSILON {
            50.0
        } else {
            (bar.close - lowest) / range * 100.0
        };

        if !rsv.is_finite() {
            return Signal::Hold;
        }

        let previous_k = self.k;
        let previous_d = self.d;
        self.k = (2.0 * self.k + rsv) / 3.0;
        self.d = (2.0 * self.d + self.k) / 3.0;

        let signal = match (self.previous_k, self.previous_d) {
            (Some(old_k), Some(old_d))
                if old_k <= old_d && self.k > self.d && self.k <= self.oversold =>
            {
                Signal::Buy
            }
            (Some(old_k), Some(old_d))
                if old_k >= old_d && self.k < self.d && self.k >= self.overbought =>
            {
                Signal::Sell
            }
            _ => Signal::Hold,
        };

        self.previous_k = Some(previous_k);
        self.previous_d = Some(previous_d);
        signal
    }
}

impl IndicatorStrategy for KdjCrossStrategy {
    fn indicator_requests(&self) -> Vec<crate::indicators::IndicatorRequest> {
        Vec::new()
    }

    fn on_bar_with_indicators(
        &mut self,
        bar: &Bar,
        index: usize,
        _indicators: &crate::indicators::IndicatorView<'_, '_>,
    ) -> Signal {
        self.update(bar, index)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bar(close: f64, high: f64, low: f64) -> Bar {
        Bar {
            symbol: "TEST".into(),
            date: "2025-01-01".into(),
            open: close,
            high,
            low,
            close,
            volume: 1000.0,
            amount: None,
        }
    }

    #[test]
    fn waits_for_the_full_lookback_window() {
        let mut strategy = KdjCrossStrategy::new(3, 20.0, 80.0);
        assert_eq!(strategy.update(&bar(10.0, 11.0, 9.0), 0), Signal::Hold);
        assert_eq!(strategy.update(&bar(10.5, 12.0, 9.5), 1), Signal::Hold);
        assert_eq!(strategy.update(&bar(11.0, 12.0, 10.0), 2), Signal::Hold);
        assert_eq!(strategy.ranges.len(), 3);
    }

    #[test]
    fn resets_state_when_a_new_backtest_starts_at_index_zero() {
        let mut strategy = KdjCrossStrategy::new(3, 20.0, 80.0);
        strategy.update(&bar(10.0, 11.0, 9.0), 0);
        strategy.update(&bar(10.5, 12.0, 9.5), 1);

        strategy.update(&bar(8.0, 9.0, 7.0), 0);
        assert_eq!(strategy.ranges.len(), 1);
        assert_eq!(strategy.k, 50.0);
        assert_eq!(strategy.d, 50.0);
    }

    #[test]
    #[should_panic(expected = "KDJ 超卖阈值必须低于超买阈值")]
    fn rejects_reversed_thresholds() {
        KdjCrossStrategy::new(9, 85.0, 15.0);
    }
}
