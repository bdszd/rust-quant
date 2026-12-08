use crate::data::Bar;
use crate::indicators::core::{Indicator, IndicatorError, IndicatorSeries};

/// 成交量加权平均价格。
///
/// 采用从输入序列起点开始的累计计算方式。
#[derive(Debug, Clone, Copy, Default)]
pub struct Vwap;

impl Indicator for Vwap {
    type Output = IndicatorSeries;

    fn calculate(&self, bars: &[Bar]) -> Result<Self::Output, IndicatorError> {
        let mut values = vec![None; bars.len()];

        // 当前累计成交量的缩放基准。
        let mut volume_scale = 0.0;

        // 缩放后的累计成交量。
        // 每笔成交量除以 volume_scale 后再累计，避免原始成交量总和溢出。
        let mut cumulative_volume = 0.0;

        // 当前累计 VWAP。
        let mut cumulative_vwap = 0.0;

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

            // 典型价格：(High + Low + Close) / 3。
            // 分别除以 3，降低三个价格直接相加时溢出的风险。
            let typical_price = bar.high / 3.0 + bar.low / 3.0 + bar.close / 3.0;

            if !typical_price.is_finite() {
                return Err(IndicatorError::NonFiniteOutput { index });
            }

            // 零成交量不会改变累计 VWAP。
            if bar.volume == 0.0 {
                continue;
            }

            if volume_scale == 0.0 {
                // 第一笔有效成交量。
                volume_scale = bar.volume;
                cumulative_volume = 1.0;
                cumulative_vwap = typical_price;
            } else {
                let normalized_volume;

                if bar.volume > volume_scale {
                    // 新成交量超过当前缩放基准。
                    // 同步缩放之前累计的成交量。
                    cumulative_volume *= volume_scale / bar.volume;
                    volume_scale = bar.volume;
                    normalized_volume = 1.0;
                } else {
                    normalized_volume = bar.volume / volume_scale;
                }

                let new_cumulative_volume = cumulative_volume + normalized_volume;

                if !new_cumulative_volume.is_finite() || new_cumulative_volume <= 0.0 {
                    return Err(IndicatorError::NonFiniteOutput { index });
                }

                // 新成交量在累计成交量中的权重。
                let weight = normalized_volume / new_cumulative_volume;

                // 在线更新加权平均值。
                // 使用凸组合，避免直接计算价格差时发生溢出。
                let new_vwap = cumulative_vwap * (1.0 - weight) + typical_price * weight;

                if !weight.is_finite() || !new_vwap.is_finite() {
                    return Err(IndicatorError::NonFiniteOutput { index });
                }

                cumulative_volume = new_cumulative_volume;
                cumulative_vwap = new_vwap;
            }

            values[index] = Some(cumulative_vwap);
        }

        Ok(IndicatorSeries::new(values))
    }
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
    fn calculates_cumulative_vwap() {
        let bars = vec![
            make_bar("20240101", 11.0, 9.0, 10.0, 100.0),
            make_bar("20240102", 13.0, 11.0, 12.0, 200.0),
            make_bar("20240103", 12.0, 10.0, 11.0, 100.0),
        ];

        let result = Vwap.calculate(&bars).unwrap();

        assert_eq!(result.len(), 3);

        assert!((result.get(0).unwrap() - 10.0).abs() < 1e-10);
        assert!((result.get(1).unwrap() - (10.0 * 100.0 + 12.0 * 200.0) / 300.0).abs() < 1e-10);
        assert!((result.get(2).unwrap() - 11.25).abs() < 1e-10);
    }

    #[test]
    fn zero_volume_produces_none_until_volume_exists() {
        let bars = vec![
            make_bar("20240101", 11.0, 9.0, 10.0, 0.0),
            make_bar("20240102", 12.0, 10.0, 11.0, 100.0),
        ];

        let result = Vwap.calculate(&bars).unwrap();

        assert_eq!(result.get(0), None);
        assert_eq!(result.get(1), Some(11.0));
    }

    #[test]
    fn rejects_negative_volume() {
        let bars = vec![make_bar("20240101", 11.0, 9.0, 10.0, -1.0)];

        let result = Vwap.calculate(&bars);

        assert!(matches!(
            result,
            Err(IndicatorError::InvalidInput { index: 0, .. })
        ));
    }

    #[test]
    fn rejects_invalid_price_range() {
        let bars = vec![make_bar("20240101", 9.0, 10.0, 10.0, 100.0)];

        let result = Vwap.calculate(&bars);

        assert!(matches!(
            result,
            Err(IndicatorError::InvalidInput { index: 0, .. })
        ));
    }

    #[test]
    fn handles_large_prices_and_volumes() {
        let bars = vec![
            make_bar("20240101", 1e200, 1e200, 1e200, 1e200),
            make_bar("20240102", 1e200, 1e200, 1e200, 1e200),
        ];

        let result = Vwap.calculate(&bars).unwrap();

        assert_eq!(result.get(0), Some(1e200));
        assert_eq!(result.get(1), Some(1e200));
    }

    #[test]
    fn handles_cumulative_volume_larger_than_f64_max() {
        let bars = vec![
            make_bar("20240101", 10.0, 10.0, 10.0, f64::MAX),
            make_bar("20240102", 20.0, 20.0, 20.0, f64::MAX),
        ];

        let result = Vwap.calculate(&bars).unwrap();

        assert_eq!(result.get(0), Some(10.0));
        assert!((result.get(1).unwrap() - 15.0).abs() < 1e-10);
    }

    #[test]
    fn handles_opposite_extreme_prices() {
        let bars = vec![
            make_bar("20240101", -1e308, -1e308, -1e308, 100.0),
            make_bar("20240102", 1e308, 1e308, 1e308, 100.0),
        ];

        let result = Vwap.calculate(&bars).unwrap();

        assert_eq!(result.get(0), Some(-1e308));
        assert!(result.get(1).unwrap().abs() < 1e-10);
    }
}
