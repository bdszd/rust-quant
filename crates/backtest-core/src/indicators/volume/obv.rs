use crate::data::Bar;
use crate::indicators::core::{Indicator, IndicatorError, IndicatorSeries};

/// 能量潮指标（On-Balance Volume）。
///
/// 根据收盘价相对于前一根 K 线的变化方向，
/// 累计增加或减少当前成交量。
#[derive(Debug, Clone, Copy, Default)]
pub struct Obv;

impl Indicator for Obv {
    type Output = IndicatorSeries;

    fn calculate(&self, bars: &[Bar]) -> Result<Self::Output, IndicatorError> {
        let mut values = vec![None; bars.len()];

        if bars.is_empty() {
            return Ok(IndicatorSeries::new(values));
        }

        let mut obv = 0.0;
        let mut previous_close = None;

        for (index, bar) in bars.iter().enumerate() {
            if !bar.close.is_finite() {
                return Err(IndicatorError::InvalidInput {
                    index,
                    reason: "收盘价不是有效的有限数值",
                });
            }

            if !bar.volume.is_finite() || bar.volume < 0.0 {
                return Err(IndicatorError::InvalidInput {
                    index,
                    reason: "成交量必须是非负有限数值",
                });
            }

            if let Some(previous) = previous_close {
                if bar.close > previous {
                    obv += bar.volume;
                } else if bar.close < previous {
                    obv -= bar.volume;
                }

                // 收盘价相等时，OBV 保持不变。
            }

            if !obv.is_finite() {
                return Err(IndicatorError::NonFiniteOutput { index });
            }

            values[index] = Some(obv);
            previous_close = Some(bar.close);
        }

        Ok(IndicatorSeries::new(values))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_bar(date: &str, close: f64, volume: f64) -> Bar {
        Bar {
            symbol: "000001.SZ".to_string(),
            date: date.to_string(),
            open: close,
            high: close + 1.0,
            low: close - 1.0,
            close,
            volume,
            amount: None,
        }
    }

    #[test]
    fn calculates_obv() {
        let bars = vec![
            make_bar("20240101", 10.0, 100.0),
            make_bar("20240102", 11.0, 200.0),
            make_bar("20240103", 12.0, 150.0),
            make_bar("20240104", 11.0, 80.0),
            make_bar("20240105", 11.0, 120.0),
            make_bar("20240106", 13.0, 300.0),
        ];

        let result = Obv.calculate(&bars).unwrap();

        assert_eq!(result.get(0), Some(0.0));
        assert_eq!(result.get(1), Some(200.0));
        assert_eq!(result.get(2), Some(350.0));
        assert_eq!(result.get(3), Some(270.0));
        assert_eq!(result.get(4), Some(270.0));
        assert_eq!(result.get(5), Some(570.0));
    }

    #[test]
    fn returns_empty_series_for_empty_input() {
        let result = Obv.calculate(&[]).unwrap();

        assert!(result.is_empty());
    }

    #[test]
    fn first_bar_volume_does_not_affect_obv() {
        let bars = vec![
            make_bar("20240101", 10.0, 1000.0),
            make_bar("20240102", 11.0, 200.0),
        ];

        let result = Obv.calculate(&bars).unwrap();

        assert_eq!(result.get(0), Some(0.0));
        assert_eq!(result.get(1), Some(200.0));
    }

    #[test]
    fn unchanged_close_keeps_obv_unchanged() {
        let bars = vec![
            make_bar("20240101", 10.0, 100.0),
            make_bar("20240102", 11.0, 200.0),
            make_bar("20240103", 11.0, 500.0),
        ];

        let result = Obv.calculate(&bars).unwrap();

        assert_eq!(result.get(1), Some(200.0));
        assert_eq!(result.get(2), Some(200.0));
    }

    #[test]
    fn zero_volume_does_not_change_obv() {
        let bars = vec![
            make_bar("20240101", 10.0, 100.0),
            make_bar("20240102", 11.0, 0.0),
            make_bar("20240103", 9.0, 0.0),
        ];

        let result = Obv.calculate(&bars).unwrap();

        assert_eq!(result.get(0), Some(0.0));
        assert_eq!(result.get(1), Some(0.0));
        assert_eq!(result.get(2), Some(0.0));
    }

    #[test]
    fn rejects_negative_volume() {
        let bars = vec![
            make_bar("20240101", 10.0, 100.0),
            make_bar("20240102", 11.0, -1.0),
        ];

        let result = Obv.calculate(&bars);

        assert!(matches!(
            result,
            Err(IndicatorError::InvalidInput { index: 1, .. })
        ));
    }

    #[test]
    fn rejects_nan_close() {
        let bars = vec![
            make_bar("20240101", 10.0, 100.0),
            make_bar("20240102", f64::NAN, 200.0),
        ];

        let result = Obv.calculate(&bars);

        assert!(matches!(
            result,
            Err(IndicatorError::InvalidInput { index: 1, .. })
        ));
    }

    #[test]
    fn returns_error_when_obv_overflows() {
        let bars = vec![
            make_bar("20240101", 10.0, 0.0),
            make_bar("20240102", 11.0, f64::MAX),
            make_bar("20240103", 12.0, f64::MAX),
        ];

        let result = Obv.calculate(&bars);

        assert!(matches!(
            result,
            Err(IndicatorError::NonFiniteOutput { index: 2 })
        ));
    }
}
