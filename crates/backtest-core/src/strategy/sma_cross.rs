use super::{IndicatorStrategy, Signal, Strategy};
use crate::data::Bar;
use crate::indicators::{
    core::{IndicatorOutput, IndicatorRequest},
    sma,
    IndicatorCalculator,
};

pub struct SmaCrossStrategy {
    short_window: usize,
    long_window: usize,
    closes: Vec<f64>,
}

impl SmaCrossStrategy {
    pub fn new(short_window: usize, long_window: usize) -> Self {
        assert!(short_window > 0);
        assert!(long_window > short_window);

        Self {
            short_window,
            long_window,
            closes: Vec::new(),
        }
    }
}

impl Strategy for SmaCrossStrategy {
    fn on_bar(&mut self, bar: &Bar) -> Signal {
        self.closes.push(bar.close);

        if self.closes.len() < self.long_window + 1 {
            return Signal::Hold;
        }

        let len = self.closes.len();

        let short_now = sma(&self.closes, self.short_window);
        let long_now = sma(&self.closes, self.long_window);

        let short_prev = sma(&self.closes[..len - 1], self.short_window);
        let long_prev = sma(&self.closes[..len - 1], self.long_window);

        let (Some(short_now), Some(long_now), Some(short_prev), Some(long_prev)) =
            (short_now, long_now, short_prev, long_prev)
        else {
            return Signal::Hold;
        };

        if short_prev <= long_prev && short_now > long_now {
            Signal::Buy
        } else if short_prev >= long_prev && short_now < long_now {
            Signal::Sell
        } else {
            Signal::Hold
        }
    }
}

impl IndicatorStrategy for SmaCrossStrategy {
    fn indicator_requests(&self) -> Vec<IndicatorRequest> {
        vec![
            IndicatorRequest::Sma {
                window: self.short_window,
            },
            IndicatorRequest::Sma {
                window: self.long_window,
            },
        ]
    }

    fn on_bar_with_indicators(
        &mut self,
        _bar: &Bar,
        index: usize,
        indicators: &IndicatorCalculator<'_>,
    ) -> Signal {
        if index == 0 {
            return Signal::Hold;
        }

        let short_series = indicators
            .get_cached(&IndicatorRequest::Sma {
                window: self.short_window,
            })
            .and_then(|output| match output {
                IndicatorOutput::Series(series) => Some(series),
                IndicatorOutput::Macd(_) | IndicatorOutput::Bollinger(_) => None,
            });

        let long_series = indicators
            .get_cached(&IndicatorRequest::Sma {
                window: self.long_window,
            })
            .and_then(|output| match output {
                IndicatorOutput::Series(series) => Some(series),
                IndicatorOutput::Macd(_) | IndicatorOutput::Bollinger(_) => None,
            });

        let (Some(short_series), Some(long_series)) = (short_series, long_series) else {
            return Signal::Hold;
        };

        let (Some(short_now), Some(long_now), Some(short_prev), Some(long_prev)) = (
            short_series.get(index),
            long_series.get(index),
            short_series.get(index - 1),
            long_series.get(index - 1),
        ) else {
            return Signal::Hold;
        };

        if short_prev <= long_prev && short_now > long_now {
            Signal::Buy
        } else if short_prev >= long_prev && short_now < long_now {
            Signal::Sell
        } else {
            Signal::Hold
        }
    }
}
