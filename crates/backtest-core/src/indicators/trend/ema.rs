use crate::data::Bar;
use crate::indicators::core::{Indicator, IndicatorError, IndicatorSeries};

/// 指数移动平均线（Exponential Moving Average）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ema {
    window: usize,
}

impl Ema {
    pub fn new(window: usize) -> Self {
        Self { window }
    }

    pub fn window(&self) -> usize {
        self.window
    }
}

impl Indicator for Ema {
    type Output = IndicatorSeries;

    fn calculate(&self, bars: &[Bar]) -> Result<Self::Output, IndicatorError> {
        let prices: Vec<f64> = bars.iter().map(|bar| bar.close).collect();

        let values = calculate_ema(&prices, self.window)?;

        Ok(IndicatorSeries::new(values))
    }
}

/// 根据价格序列计算 EMA。
///
/// 返回结果与 prices 等长。
/// 数据不足的位置使用 None 表示。
///
/// pub(super) 表示这个函数对 trend 模块及其内部模块可见，
/// 其他无关模块不能直接调用。
pub(super) fn calculate_ema(
    prices: &[f64],
    window: usize,
) -> Result<Vec<Option<f64>>, IndicatorError> {
    if window == 0 {
        return Err(IndicatorError::InvalidPeriod { period: window });
    }

    let mut values = vec![None; prices.len()];

    for (index, price) in prices.iter().enumerate() {
        if !price.is_finite() {
            return Err(IndicatorError::InvalidInput {
                index,
                reason: "收盘价不是有效的有限数值",
            });
        }
    }

    if prices.len() < window {
        return Ok(values);
    }

    let alpha = 2.0 / (window as f64 + 1.0);

    // 使用增量加权平均初始化 SMA。
    //
    // 避免直接累加所有价格，降低中间值溢出的风险。
    let mut previous_ema = prices[0];

    for (index, price) in prices.iter().enumerate().take(window).skip(1) {
        let count = (index + 1) as f64;
        let previous_weight = (count - 1.0) / count;
        let current_weight = 1.0 / count;

        previous_ema = previous_ema * previous_weight + price * current_weight;

        if !previous_ema.is_finite() {
            return Err(IndicatorError::NonFiniteOutput { index });
        }
    }

    // 第一个有效 EMA 位于索引 window - 1。
    values[window - 1] = Some(previous_ema);

    // 后续使用 EMA 递推公式。
    for (index, value) in values.iter_mut().enumerate().skip(window) {
        let current_price = prices[index];

        let current_ema = alpha * current_price + (1.0 - alpha) * previous_ema;

        if !current_ema.is_finite() {
            return Err(IndicatorError::NonFiniteOutput { index });
        }

        *value = Some(current_ema);
        previous_ema = current_ema;
    }

    Ok(values)
}

#[cfg(test)]
mod tests {
    use super::calculate_ema;

    #[test]
    fn calculates_ema_with_sma_initialization() {
        let prices = [10.0, 12.0, 14.0, 16.0];

        let values = calculate_ema(&prices, 3).unwrap();

        assert_eq!(values[0], None);
        assert_eq!(values[1], None);
        assert_eq!(values[2], Some(12.0));
        assert_eq!(values[3], Some(14.0));
    }

    #[test]
    fn returns_none_when_data_is_insufficient() {
        let prices = [10.0, 12.0];

        let values = calculate_ema(&prices, 3).unwrap();

        assert_eq!(values, vec![None, None]);
    }

    #[test]
    fn returns_error_for_zero_window() {
        let result = calculate_ema(&[10.0, 12.0], 0);

        assert!(result.is_err());
    }

    #[test]
    fn returns_error_for_non_finite_price() {
        let prices = [10.0, f64::NAN, 14.0];

        let result = calculate_ema(&prices, 2);

        assert!(result.is_err());
    }

    #[test]
    fn handles_large_finite_prices_during_initialization() {
        let prices = [1.0e308, 1.0e308];

        let values = calculate_ema(&prices, 2).unwrap();

        assert_eq!(values[0], None);
        assert_eq!(values[1], Some(1.0e308));
    }

    #[test]
    fn supports_negative_prices() {
        let prices = [-10.0, -12.0, -14.0];

        let values = calculate_ema(&prices, 2).unwrap();

        assert_eq!(values[0], None);
        assert_eq!(values[1], Some(-11.0));
        assert_eq!(values[2], Some(-13.0));
    }
}
