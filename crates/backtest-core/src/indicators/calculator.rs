use std::collections::HashMap;

use crate::data::Bar;
use crate::indicators::{
    core::{Indicator, IndicatorError, IndicatorOutput, IndicatorRequest},
    momentum::Rsi,
    trend::{Ema, Macd, Sma},
    volatility::{Atr, BollingerBands},
    volume::{Mfi, Obv, Vwap},
};

/// MACD 多序列输出中的具体序列。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MacdLine {
    Dif,
    Dea,
    Histogram,
}

/// 当前 K 线可见的指标数据视图。
///
/// 通过 `bars_ago` 读取当前或历史位置；不能读取当前索引之后的数据。
/// 该视图只在策略回调期间借用计算器，不拥有或复制指标序列。
pub struct IndicatorView<'view, 'bars> {
    calculator: &'view IndicatorCalculator<'bars>,
    current_index: usize,
}

impl<'view, 'bars> IndicatorView<'view, 'bars> {
    pub(crate) fn new(
        calculator: &'view IndicatorCalculator<'bars>,
        current_index: usize,
    ) -> Self {
        Self {
            calculator,
            current_index,
        }
    }

    /// 当前策略回调对应的行情索引。
    pub fn current_index(&self) -> usize {
        self.current_index
    }

    /// 读取 MACD 的 DIF、DEA 或 Histogram 在当前/历史位置的值。
    ///
    /// `bars_ago = 0` 表示当前 K 线，`bars_ago = 1` 表示上一根 K 线。
    /// 超出历史范围、未缓存请求或请求类型不匹配时返回 None。
    pub fn macd_value(
        &self,
        request: &IndicatorRequest,
        line: MacdLine,
        bars_ago: usize,
    ) -> Option<f64> {
        let index = self.current_index.checked_sub(bars_ago)?;
        let output = self.calculator.get_cached(request)?.as_macd()?;
        let series = match line {
            MacdLine::Dif => &output.dif,
            MacdLine::Dea => &output.dea,
            MacdLine::Histogram => &output.histogram,
        };
        series.get(index)
    }

    /// 读取布林带上轨在当前或历史位置的值。
    pub fn bollinger_upper_value(
        &self,
        request: &IndicatorRequest,
        bars_ago: usize,
    ) -> Option<f64> {
        let index = self.current_index.checked_sub(bars_ago)?;
        self.calculator
            .get_cached(request)?
            .as_bollinger()?
            .upper
            .get(index)
    }

    /// 读取布林带下轨在当前或历史位置的值。
    pub fn bollinger_lower_value(
        &self,
        request: &IndicatorRequest,
        bars_ago: usize,
    ) -> Option<f64> {
        let index = self.current_index.checked_sub(bars_ago)?;
        self.calculator
            .get_cached(request)?
            .as_bollinger()?
            .lower
            .get(index)
    }

    /// 读取单序列指标在当前或历史位置的值。
    ///
    /// `bars_ago = 0` 表示当前 K 线，`bars_ago = 1` 表示上一根 K 线。
    /// 超出历史范围、未缓存请求或指标类型不匹配时返回 None。
    pub fn series_value(
        &self,
        request: &IndicatorRequest,
        bars_ago: usize,
    ) -> Option<f64> {
        let index = self.current_index.checked_sub(bars_ago)?;
        self.calculator
            .get_cached(request)?
            .as_series()?
            .get(index)
    }
}

/// 绑定到一份不可变行情切片的批量指标计算器。
///
/// 缓存只属于当前计算器实例：
/// - 同一实例中，相同请求只计算一次。
/// - 不同实例拥有独立缓存，不会跨回测或数据集共享结果。
/// - 行情通过不可变借用绑定，计算器存活期间输入数据不能被修改。
pub struct IndicatorCalculator<'a> {
    bars: &'a [Bar],
    cache: HashMap<IndicatorRequest, IndicatorOutput>,
}

impl<'a> IndicatorCalculator<'a> {
    pub fn new(bars: &'a [Bar]) -> Self {
        Self {
            bars,
            cache: HashMap::new(),
        }
    }

    /// 计算指标；若当前数据上下文中已有相同请求，则直接返回缓存结果。
    ///
    /// 返回引用由计算器持有。调用方不需要复制整条指标序列。
    pub fn calculate(
        &mut self,
        request: IndicatorRequest,
    ) -> Result<&IndicatorOutput, IndicatorError> {
        if !self.cache.contains_key(&request) {
            let output = self.calculate_uncached(request)?;
            self.cache.insert(request, output);
        }

        // 刚刚插入或之前已经存在，因此此处必然能够取到。
        Ok(self.cache.get(&request).expect("指标结果已写入缓存"))
    }

    /// 读取已经存在的缓存结果，不触发新的计算。
    pub fn get_cached(&self, request: &IndicatorRequest) -> Option<&IndicatorOutput> {
        self.cache.get(request)
    }

    /// 当前计算器已经缓存的不同指标请求数量。
    pub fn cached_count(&self) -> usize {
        self.cache.len()
    }

    /// 清空当前行情上下文中的指标缓存。
    pub fn clear_cache(&mut self) {
        self.cache.clear();
    }

    fn calculate_uncached(
        &self,
        request: IndicatorRequest,
    ) -> Result<IndicatorOutput, IndicatorError> {
        let output = match request {
            IndicatorRequest::Sma { window } => {
                IndicatorOutput::Series(Sma::new(window).calculate(self.bars)?)
            }
            IndicatorRequest::Ema { window } => {
                IndicatorOutput::Series(Ema::new(window).calculate(self.bars)?)
            }
            IndicatorRequest::Macd {
                fast_period,
                slow_period,
                signal_period,
            } => IndicatorOutput::Macd(
                Macd::new(fast_period, slow_period, signal_period).calculate(self.bars)?,
            ),
            IndicatorRequest::Rsi { period } => {
                IndicatorOutput::Series(Rsi::new(period).calculate(self.bars)?)
            }
            IndicatorRequest::Atr { period } => {
                IndicatorOutput::Series(Atr::new(period).calculate(self.bars)?)
            }
            IndicatorRequest::Bollinger { window, multiplier } => {
                IndicatorOutput::Bollinger(
                    BollingerBands::new(window, multiplier).calculate(self.bars)?,
                )
            }
            IndicatorRequest::Vwap => {
                IndicatorOutput::Series(Vwap.calculate(self.bars)?)
            }
            IndicatorRequest::Obv => {
                IndicatorOutput::Series(Obv.calculate(self.bars)?)
            }
            IndicatorRequest::Mfi { period } => {
                IndicatorOutput::Series(Mfi::new(period).calculate(self.bars)?)
            }
        };

        Ok(output)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_bar(close: f64) -> Bar {
        Bar {
            symbol: "000001.SZ".to_string(),
            date: "2024-01-01".to_string(),
            open: close,
            high: close + 1.0,
            low: close - 1.0,
            close,
            volume: 1000.0,
            amount: None,
        }
    }

    #[test]
    fn calculates_all_supported_indicator_output_kinds() {
        let bars = vec![
            make_bar(10.0),
            make_bar(11.0),
            make_bar(12.0),
            make_bar(13.0),
            make_bar(14.0),
        ];
        let mut calculator = IndicatorCalculator::new(&bars);

        assert!(matches!(
            calculator.calculate(IndicatorRequest::Sma { window: 2 }).unwrap(),
            IndicatorOutput::Series(_)
        ));
        assert!(matches!(
            calculator.calculate(IndicatorRequest::Macd {
                fast_period: 2,
                slow_period: 3,
                signal_period: 2,
            }).unwrap(),
            IndicatorOutput::Macd(_)
        ));
        assert!(matches!(
            calculator.calculate(IndicatorRequest::Bollinger {
                window: 3,
                multiplier: 2.0,
            }).unwrap(),
            IndicatorOutput::Bollinger(_)
        ));
    }

    #[test]
    fn calculates_all_nine_supported_indicators() {
        let bars = (0..40)
            .map(|index| {
                let close = 10.0 + index as f64 * 0.5 + (index % 3) as f64;
                Bar {
                    symbol: "000001.SZ".to_string(),
                    date: format!("2024-01-{:02}", index + 1),
                    open: close - 0.2,
                    high: close + 1.0,
                    low: close - 1.0,
                    close,
                    volume: 1000.0 + index as f64 * 10.0,
                    amount: None,
                }
            })
            .collect::<Vec<_>>();
        let mut calculator = IndicatorCalculator::new(&bars);

        let requests = [
            IndicatorRequest::Sma { window: 5 },
            IndicatorRequest::Ema { window: 5 },
            IndicatorRequest::Macd {
                fast_period: 2,
                slow_period: 5,
                signal_period: 3,
            },
            IndicatorRequest::Rsi { period: 5 },
            IndicatorRequest::Atr { period: 5 },
            IndicatorRequest::Bollinger {
                window: 5,
                multiplier: 2.0,
            },
            IndicatorRequest::Vwap,
            IndicatorRequest::Obv,
            IndicatorRequest::Mfi { period: 5 },
        ];

        for request in requests {
            calculator.calculate(request).unwrap();
        }

        assert_eq!(calculator.cached_count(), 9);
    }

    #[test]
    fn reuses_cached_result_for_identical_request() {
        let bars = vec![make_bar(10.0), make_bar(11.0), make_bar(12.0)];
        let mut calculator = IndicatorCalculator::new(&bars);
        let request = IndicatorRequest::Sma { window: 2 };

        let first = calculator.calculate(request).unwrap() as *const IndicatorOutput;
        let second = calculator.calculate(request).unwrap() as *const IndicatorOutput;

        assert_eq!(first, second);
        assert_eq!(calculator.cached_count(), 1);
    }

    #[test]
    fn keeps_different_parameters_in_separate_cache_entries() {
        let bars = vec![make_bar(10.0), make_bar(11.0), make_bar(12.0)];
        let mut calculator = IndicatorCalculator::new(&bars);

        calculator.calculate(IndicatorRequest::Sma { window: 2 }).unwrap();
        calculator.calculate(IndicatorRequest::Sma { window: 3 }).unwrap();
        calculator.calculate(IndicatorRequest::Bollinger {
            window: 2,
            multiplier: 2.0,
        }).unwrap();
        calculator.calculate(IndicatorRequest::Bollinger {
            window: 2,
            multiplier: 3.0,
        }).unwrap();

        assert_eq!(calculator.cached_count(), 4);
    }

    #[test]
    fn does_not_share_cache_between_data_contexts() {
        let first_bars = vec![make_bar(10.0), make_bar(10.0)];
        let second_bars = vec![make_bar(20.0), make_bar(20.0)];
        let request = IndicatorRequest::Sma { window: 2 };

        let mut first_calculator = IndicatorCalculator::new(&first_bars);
        let mut second_calculator = IndicatorCalculator::new(&second_bars);

        let first_value = first_calculator
            .calculate(request)
            .unwrap()
            .as_series()
            .unwrap()
            .get(1);
        let second_value = second_calculator
            .calculate(request)
            .unwrap()
            .as_series()
            .unwrap()
            .get(1);

        assert_eq!(first_value, Some(10.0));
        assert_eq!(second_value, Some(20.0));
    }

    #[test]
    fn does_not_cache_failed_calculations() {
        let bars = vec![make_bar(10.0)];
        let mut calculator = IndicatorCalculator::new(&bars);

        assert!(calculator
            .calculate(IndicatorRequest::Sma { window: 0 })
            .is_err());
        assert_eq!(calculator.cached_count(), 0);
    }

    #[test]
    fn indicator_view_exposes_current_and_past_values_only() {
        let bars = vec![
            make_bar(10.0),
            make_bar(20.0),
            make_bar(30.0),
            make_bar(40.0),
        ];
        let mut calculator = IndicatorCalculator::new(&bars);
        let request = IndicatorRequest::Sma { window: 1 };

        calculator.calculate(request).unwrap();

        let view = IndicatorView::new(&calculator, 2);

        assert_eq!(view.current_index(), 2);
        assert_eq!(view.series_value(&request, 0), Some(30.0));
        assert_eq!(view.series_value(&request, 1), Some(20.0));
        assert_eq!(view.series_value(&request, 2), Some(10.0));

        // bars_ago=3 would point before the beginning of this data series.
        assert_eq!(view.series_value(&request, 3), None);
    }

    #[test]
    fn clears_cache_without_changing_input_data() {
        let bars = vec![make_bar(10.0), make_bar(11.0)];
        let mut calculator = IndicatorCalculator::new(&bars);

        calculator.calculate(IndicatorRequest::Sma { window: 2 }).unwrap();
        assert_eq!(calculator.cached_count(), 1);

        calculator.clear_cache();

        assert_eq!(calculator.cached_count(), 0);
    }
}
