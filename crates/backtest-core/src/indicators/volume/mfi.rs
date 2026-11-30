use crate::data::Bar;
use crate::indicators::core::{Indicator, IndicatorError, IndicatorSeries};

/// 资金流量指标（Money Flow Index）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mfi {
    period: usize,
}

impl Mfi {
    pub fn new(period: usize) -> Self {
        Self { period }
    }

    pub fn period(&self) -> usize {
        self.period
    }
}

impl Indicator for Mfi {
    type Output = IndicatorSeries;

    fn calculate(&self, bars: &[Bar]) -> Result<Self::Output, IndicatorError> {
        let mut typical_prices = Vec::with_capacity(bars.len());
        let mut raw_flows = Vec::with_capacity(bars.len());

        for (index, bar) in bars.iter().enumerate() {
            if !bar.high.is_finite() || !bar.low.is_finite() || !bar.close.is_finite() {
                return Err(IndicatorError::InvalidInput {
                    index,
                    reason: "最高价、最低价或收盘价不是有效的有限数值",
                });
            }

            if bar.high < bar.low {
                return Err(IndicatorError::InvalidInput {
                    index,
                    reason: "最高价不能低于最低价",
                });
            }

            if !bar.volume.is_finite() || bar.volume < 0.0 {
                return Err(IndicatorError::InvalidInput {
                    index,
                    reason: "成交量必须是非负有限数值",
                });
            }

            let typical_price = bar.high / 3.0 + bar.low / 3.0 + bar.close / 3.0;
            let raw_flow = typical_price * bar.volume;

            if !typical_price.is_finite() || !raw_flow.is_finite() {
                return Err(IndicatorError::NonFiniteOutput { index });
            }

            typical_prices.push(typical_price);
            raw_flows.push(raw_flow);
        }

        calculate_mfi(&typical_prices, &raw_flows, self.period)
    }
}

fn calculate_mfi(
    typical_prices: &[f64],
    raw_flows: &[f64],
    period: usize,
) -> Result<IndicatorSeries, IndicatorError> {
    if period == 0 {
        return Err(IndicatorError::InvalidPeriod { period });
    }

    if typical_prices.len() != raw_flows.len() {
        return Err(IndicatorError::InvalidInput {
            index: 0,
            reason: "典型价格和资金流序列长度不一致",
        });
    }

    let len = typical_prices.len();
    let mut values = vec![None; len];

    // MFI 需要 period 个价格变化，
    // 因此至少需要 period + 1 根 K 线。
    if len <= period {
        return Ok(IndicatorSeries::new(values));
    }

    let mut positive_flows = vec![0.0; len];
    let mut negative_flows = vec![0.0; len];

    // 第 0 根 K 线没有前一根数据，不能判断资金流方向。
    for index in 1..len {
        if typical_prices[index] > typical_prices[index - 1] {
            positive_flows[index] = raw_flows[index];
        } else if typical_prices[index] < typical_prices[index - 1] {
            negative_flows[index] = raw_flows[index];
        }
    }

    // 从第 period 根 K 线开始计算完整窗口。
    for index in period..len {
        let start = index + 1 - period;

        // 窗口包含 start 到 index，共 period 个价格变化。
        let positive_sum: f64 = positive_flows[start..=index].iter().sum();
        let negative_sum: f64 = negative_flows[start..=index].iter().sum();

        if !positive_sum.is_finite() || !negative_sum.is_finite() {
            return Err(IndicatorError::NonFiniteOutput { index });
        }

        let mfi = if positive_sum == 0.0 && negative_sum == 0.0 {
            50.0
        } else if negative_sum == 0.0 {
            100.0
        } else if positive_sum == 0.0 {
            0.0
        } else {
            let ratio = positive_sum / negative_sum;

            if !ratio.is_finite() {
                return Err(IndicatorError::NonFiniteOutput { index });
            }

            100.0 - 100.0 / (1.0 + ratio)
        };

        if !mfi.is_finite() {
            return Err(IndicatorError::NonFiniteOutput { index });
        }

        values[index] = Some(mfi);
    }

    Ok(IndicatorSeries::new(values))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_bar(date: &str, high: f64, low: f64, close: f64, volume: f64) -> Bar {
        Bar {
            symbol: "000001.SZ".to_string(),
            date: date.to_string(),
            open: close,
            high,
            low,
            close,
            volume,
            amount: None,
        }
    }

    #[test]
    fn calculates_mfi() {
        let bars = vec![
            make_bar("20240101", 11.0, 9.0, 10.0, 100.0),
            make_bar("20240102", 12.0, 10.0, 11.0, 200.0),
            make_bar("20240103", 13.0, 11.0, 12.0, 300.0),
            make_bar("20240104", 12.0, 10.0, 11.0, 100.0),
        ];

        let result = Mfi::new(3).calculate(&bars).unwrap();

        assert_eq!(result.len(), 4);
        assert_eq!(result.first_valid_index(), Some(3));

        let value = result.get(3).unwrap();

        assert!((0.0..=100.0).contains(&value));
    }

    #[test]
    fn includes_all_flows_in_the_period_window() {
        let bars = vec![
            make_bar("20240101", 10.0, 10.0, 10.0, 100.0),
            make_bar("20240102", 12.0, 12.0, 12.0, 200.0),
            make_bar("20240103", 11.0, 11.0, 11.0, 100.0),
        ];

        let result = Mfi::new(2).calculate(&bars).unwrap();

        // 正向资金流：12 * 200 = 2400
        // 负向资金流：11 * 100 = 1100
        // MFI = 100 * 2400 / (2400 + 1100)
        let expected = 100.0 * 2400.0 / 3500.0;
        let actual = result.get(2).unwrap();

        assert!((actual - expected).abs() < 1e-10);
    }

    #[test]
    fn all_positive_flow_returns_100() {
        let bars = vec![
            make_bar("20240101", 11.0, 9.0, 10.0, 100.0),
            make_bar("20240102", 12.0, 10.0, 11.0, 100.0),
            make_bar("20240103", 13.0, 11.0, 12.0, 100.0),
        ];

        let result = Mfi::new(2).calculate(&bars).unwrap();

        assert_eq!(result.get(2), Some(100.0));
    }

    #[test]
    fn all_negative_flow_returns_zero() {
        let bars = vec![
            make_bar("20240101", 13.0, 11.0, 12.0, 100.0),
            make_bar("20240102", 12.0, 10.0, 11.0, 100.0),
            make_bar("20240103", 11.0, 9.0, 10.0, 100.0),
        ];

        let result = Mfi::new(2).calculate(&bars).unwrap();

        assert_eq!(result.get(2), Some(0.0));
    }

    #[test]
    fn zero_period_is_rejected() {
        let result = Mfi::new(0).calculate(&[]);

        assert!(matches!(
            result,
            Err(IndicatorError::InvalidPeriod { period: 0 })
        ));
    }

    #[test]
    fn insufficient_data_returns_none() {
        let bars = vec![
            make_bar("20240101", 11.0, 9.0, 10.0, 100.0),
            make_bar("20240102", 12.0, 10.0, 11.0, 100.0),
        ];

        let result = Mfi::new(3).calculate(&bars).unwrap();

        assert_eq!(result.first_valid_index(), None);
    }

    #[test]
    fn rejects_negative_volume() {
        let bars = vec![
            make_bar("20240101", 11.0, 9.0, 10.0, 100.0),
            make_bar("20240102", 12.0, 10.0, 11.0, -1.0),
        ];

        let result = Mfi::new(1).calculate(&bars);

        assert!(matches!(
            result,
            Err(IndicatorError::InvalidInput { index: 1, .. })
        ));
    }
}
