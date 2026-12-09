use std::collections::VecDeque;

use crate::data::Bar;

use super::super::core::{IndicatorStrategy, Signal};

/// Donchian 通道突破策略。
///
/// 当前收盘价突破此前 N 根 K 线的最高价时买入；
/// 跌破此前 N 根 K 线的最低价时卖出。
/// 当前 K 线只在完成信号判断后加入窗口，避免把自身高低价用于突破判断。
pub struct DonchianBreakoutStrategy {
    window: usize,
    ranges: VecDeque<(f64, f64)>,
}

impl DonchianBreakoutStrategy {
    pub fn new(window: usize) -> Self {
        assert!(window > 0, "Donchian 窗口必须大于 0");
        Self {
            window,
            ranges: VecDeque::with_capacity(window),
        }
    }

    pub fn window(&self) -> usize {
        self.window
    }

    fn update(&mut self, bar: &Bar, index: usize) -> Signal {
        if index == 0 {
            self.ranges.clear();
        }

        if !bar.high.is_finite()
            || !bar.low.is_finite()
            || !bar.close.is_finite()
            || bar.high < bar.low
        {
            self.ranges.clear();
            return Signal::Hold;
        }

        let signal = if self.ranges.len() < self.window {
            Signal::Hold
        } else {
            let upper = self
                .ranges
                .iter()
                .map(|(high, _)| *high)
                .fold(f64::NEG_INFINITY, f64::max);
            let lower = self
                .ranges
                .iter()
                .map(|(_, low)| *low)
                .fold(f64::INFINITY, f64::min);

            if bar.close > upper {
                Signal::Buy
            } else if bar.close < lower {
                Signal::Sell
            } else {
                Signal::Hold
            }
        };

        self.ranges.push_back((bar.high, bar.low));
        if self.ranges.len() > self.window {
            self.ranges.pop_front();
        }

        signal
    }
}

impl IndicatorStrategy for DonchianBreakoutStrategy {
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
    fn breaks_only_against_the_previous_complete_window() {
        let mut strategy = DonchianBreakoutStrategy::new(2);
        assert_eq!(strategy.update(&bar(10.0, 11.0, 9.0), 0), Signal::Hold);
        assert_eq!(strategy.update(&bar(10.0, 10.5, 9.5), 1), Signal::Hold);
        assert_eq!(strategy.update(&bar(12.0, 12.5, 10.0), 2), Signal::Buy);
        assert_eq!(strategy.update(&bar(8.0, 9.0, 7.5), 3), Signal::Sell);
    }

    #[test]
    fn resets_window_when_a_new_backtest_starts_at_index_zero() {
        let mut strategy = DonchianBreakoutStrategy::new(2);
        strategy.update(&bar(10.0, 11.0, 9.0), 0);
        strategy.update(&bar(10.0, 10.5, 9.5), 1);

        strategy.update(&bar(20.0, 21.0, 19.0), 0);
        assert_eq!(strategy.ranges.len(), 1);
        assert_eq!(strategy.ranges.front(), Some(&(21.0, 19.0)));
    }

    #[test]
    #[should_panic(expected = "Donchian 窗口必须大于 0")]
    fn rejects_zero_window() {
        DonchianBreakoutStrategy::new(0);
    }
}
