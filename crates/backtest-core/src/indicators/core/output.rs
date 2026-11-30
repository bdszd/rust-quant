use super::IndicatorSeries;
use crate::indicators::{trend::MacdOutput, volatility::BollingerOutput};

/// 统一指标计算结果。
///
/// 保留 MACD 和布林带各自的多序列结构，不把它们压平成单条序列。
#[derive(Debug, Clone, PartialEq)]
pub enum IndicatorOutput {
    Series(IndicatorSeries),
    Macd(MacdOutput),
    Bollinger(BollingerOutput),
}

impl IndicatorOutput {
    pub fn as_series(&self) -> Option<&IndicatorSeries> {
        match self {
            Self::Series(series) => Some(series),
            Self::Macd(_) | Self::Bollinger(_) => None,
        }
    }

    pub fn as_macd(&self) -> Option<&MacdOutput> {
        match self {
            Self::Macd(output) => Some(output),
            Self::Series(_) | Self::Bollinger(_) => None,
        }
    }

    pub fn as_bollinger(&self) -> Option<&BollingerOutput> {
        match self {
            Self::Bollinger(output) => Some(output),
            Self::Series(_) | Self::Macd(_) => None,
        }
    }
}
