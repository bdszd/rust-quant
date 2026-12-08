use std::collections::VecDeque;

use crate::data::Bar;

use super::super::core::{IndicatorStrategy, Signal};

/// ROC 动量策略。
///
/// ROC = (当前收盘价 / N 根前收盘价 - 1) × 100。
/// ROC 从零轴下方上穿零轴时买入，从零轴上方下穿零轴时卖出。
pub struct RocMomentumStrategy {
    period: usize,
    closes: VecDeque<f64>,
    previous_roc: Option<f64>,
}

impl RocMomentumStrategy {
    pub fn new(period: usize) -> Self {
        assert!(period > 0, "ROC 周期必须大于 0");
        Self {
            period,
            closes: VecDeque::with_capacity(period + 1),
            previous_roc: None,
        }
    }

    pub fn period(&self) -> usize {
        self.period
    }

    fn update(&mut self, bar: &Bar, index: usize) -> Signal {
        if index == 0 {
            self.closes.clear();
            self.previous_roc = None;
        }

        if !bar.close.is_finite() || bar.close <= 0.0 {
            self.closes.clear();
            self.previous_roc = None;
            return Signal::Hold;
        }

        self.closes.push_back(bar.close);
        if self.closes.len() > self.period + 1 {
            self.closes.pop_front();
        }

        if self.closes.len() < self.period + 1 {
            return Signal::Hold;
        }

        let oldest_close = *self.closes.front().expect("窗口长度已检查");
        let roc = (bar.close / oldest_close - 1.0) * 100.0;
        if !roc.is_finite() {
            self.previous_roc = None;
            return Signal::Hold;
        }

        let signal = match self.previous_roc {
            Some(previous) if previous <= 0.0 && roc > 0.0 => Signal::Buy,
            Some(previous) if previous >= 0.0 && roc < 0.0 => Signal::Sell,
            _ => Signal::Hold,
        };
        self.previous_roc = Some(roc);
        signal
    }
}

impl IndicatorStrategy for RocMomentumStrategy {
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

    fn bar(close: f64) -> Bar {
        Bar {
            symbol: "TEST".into(),
            date: "2025-01-01".into(),
            open: close,
            high: close + 1.0,
            low: close - 1.0,
            close,
            volume: 1000.0,
            amount: None,
        }
    }

    #[test]
    fn buys_when_roc_crosses_above_zero_and_sells_when_crosses_below() {
        let mut strategy = RocMomentumStrategy::new(2);
        let closes = [10.0, 9.0, 8.0, 9.0, 10.0, 9.0, 8.0];
        let signals = closes
            .iter()
            .enumerate()
            .map(|(index, close)| strategy.update(&bar(*close), index))
            .collect::<Vec<_>>();

        assert_eq!(
            signals,
            vec![
                Signal::Hold,
                Signal::Hold,
                Signal::Hold,
                Signal::Hold,
                Signal::Buy,
                Signal::Hold,
                Signal::Sell,
            ]
        );
    }

    #[test]
    fn resets_state_when_a_new_backtest_starts_at_index_zero() {
        let mut strategy = RocMomentumStrategy::new(2);
        strategy.update(&bar(10.0), 0);
        strategy.update(&bar(9.0), 1);
        strategy.update(&bar(8.0), 2);

        assert_eq!(strategy.update(&bar(10.0), 0), Signal::Hold);
        assert_eq!(strategy.closes.len(), 1);
        assert_eq!(strategy.previous_roc, None);
    }
}
