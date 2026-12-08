
use crate::data::Bar;
use crate::indicators::core::{Indicator, IndicatorError, IndicatorSeries};

/// 简单移动平均线（Simple Moving Average）。
///
/// 对最近 `window` 根 K 线的收盘价计算算术平均值。
///
/// 输出序列与输入 K 线一一对应：
/// - 预热期返回 None。
/// - 收集到完整窗口后返回 SMA。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sma {
    window: usize,
}

impl Sma {
    pub fn new(window: usize) -> Self {
        Self { window }
    }

    pub fn window(&self) -> usize {
        self.window
    }
}

/// 使用 Kahan 补偿求和，降低连续加减产生的浮点舍入误差。
fn add_compensated(
    sum: &mut f64,
    compensation: &mut f64,
    value: f64,
) {
    let adjusted_value = value - *compensation;
    let next_sum = *sum + adjusted_value;

    *compensation = (next_sum - *sum) - adjusted_value;
    *sum = next_sum;
}

impl Indicator for Sma {
    type Output = IndicatorSeries;

    fn calculate(&self, bars: &[Bar]) -> Result<Self::Output, IndicatorError> {
        if self.window == 0 {
            return Err(IndicatorError::InvalidPeriod {
                period: self.window,
            });
        }

        let mut values = vec![None; bars.len()];

        // 先除以窗口大小，再进行滚动求和，
        // 避免直接累加大数时发生不必要的溢出。
        let window_f64 = self.window as f64;

        let mut sum = 0.0;
        let mut compensation = 0.0;

        for (index, bar) in bars.iter().enumerate() {
            let close = bar.close;

            if !close.is_finite() {
                return Err(IndicatorError::InvalidInput {
                    index,
                    reason: "close price must be finite",
                });
            }

            // 加入当前收盘价。
            add_compensated(
                &mut sum,
                &mut compensation,
                close / window_f64,
            );

            // 移除窗口之外的收盘价。
            if index >= self.window {
                let outgoing_close = bars[index - self.window].close;

                add_compensated(
                    &mut sum,
                    &mut compensation,
                    -outgoing_close / window_f64,
                );
            }

            if !sum.is_finite() || !compensation.is_finite() {
                return Err(IndicatorError::NonFiniteOutput { index });
            }

            if index >= self.window - 1 {
                values[index] = Some(sum);
            }
        }

        Ok(IndicatorSeries::new(values))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::Bar;

    fn make_bar(close: f64) -> Bar {
        Bar {
            symbol: "000001.SZ".to_string(),
            date: "2024-01-01".to_string(),
            open: close,
            high: close,
            low: close,
            close,
            volume: 1000.0,
            amount: None,
        }
    }

    #[test]
    fn calculates_simple_moving_average() {
        let bars = vec![
            make_bar(10.0),
            make_bar(20.0),
            make_bar(30.0),
            make_bar(40.0),
            make_bar(50.0),
        ];

        let result = Sma::new(3).calculate(&bars).unwrap();

        assert_eq!(
            result.values(),
            &[None, None, Some(20.0), Some(30.0), Some(40.0)]
        );
    }

    #[test]
    fn returns_none_during_warmup_period() {
        let bars = vec![make_bar(10.0), make_bar(20.0)];

        let result = Sma::new(3).calculate(&bars).unwrap();

        assert_eq!(result.values(), &[None, None]);
    }

    #[test]
    fn supports_window_of_one() {
        let bars = vec![
            make_bar(10.0),
            make_bar(20.0),
            make_bar(30.0),
        ];

        let result = Sma::new(1).calculate(&bars).unwrap();

        assert_eq!(
            result.values(),
            &[Some(10.0), Some(20.0), Some(30.0)]
        );
    }

    #[test]
    fn rejects_zero_window() {
        let bars = vec![make_bar(10.0)];

        let result = Sma::new(0).calculate(&bars);

        assert!(matches!(
            result,
            Err(IndicatorError::InvalidPeriod { period: 0 })
        ));
    }

    #[test]
    fn rejects_non_finite_input() {
        let bars = vec![
            make_bar(10.0),
            make_bar(f64::NAN),
        ];

        let result = Sma::new(2).calculate(&bars);

        assert!(matches!(
            result,
            Err(IndicatorError::InvalidInput { index: 1, .. })
        ));
    }

    #[test]
    fn handles_large_finite_prices() {
        let bars = vec![
            make_bar(1e308),
            make_bar(1e308),
        ];

        let result = Sma::new(2).calculate(&bars).unwrap();

        assert_eq!(result.values()[1], Some(1e308));
    }

    #[test]
    fn supports_negative_prices() {
        let bars = vec![
            make_bar(-10.0),
            make_bar(-20.0),
            make_bar(-30.0),
        ];

        let result = Sma::new(2).calculate(&bars).unwrap();

        assert_eq!(
            result.values(),
            &[None, Some(-15.0), Some(-25.0)]
        );
    }

    #[test]
    fn handles_opposite_extreme_prices() {
        let bars = vec![
            make_bar(f64::MAX),
            make_bar(-f64::MAX),
            make_bar(f64::MAX),
        ];

        let result = Sma::new(2).calculate(&bars).unwrap();

        assert_eq!(result.values()[1], Some(0.0));
        assert_eq!(result.values()[2], Some(0.0));
    }
}
