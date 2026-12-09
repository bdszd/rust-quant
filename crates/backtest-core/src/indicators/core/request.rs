use std::hash::{Hash, Hasher};

/// 一次批量指标计算请求。
///
/// 请求参数参与相等性和哈希计算，因此不同参数不会共用缓存。
#[derive(Debug, Clone, Copy)]
pub enum IndicatorRequest {
    Sma {
        window: usize,
    },
    Ema {
        window: usize,
    },
    Macd {
        fast_period: usize,
        slow_period: usize,
        signal_period: usize,
    },
    Rsi { period: usize },
    Atr { period: usize },
    Bollinger { window: usize, multiplier: f64 },
    Vwap,
    Obv,
    Mfi { period: usize },
}

impl PartialEq for IndicatorRequest {
    fn eq(&self, other: &Self) -> bool {
        use IndicatorRequest::*;

        match (self, other) {
            (Sma { window: a }, Sma { window: b })
            | (Ema { window: a }, Ema { window: b }) => a == b,
            (
                Macd {
                    fast_period: af,
                    slow_period: as_,
                    signal_period: ag,
                },
                Macd {
                    fast_period: bf,
                    slow_period: bs,
                    signal_period: bg,
                },
            ) => af == bf && as_ == bs && ag == bg,
            (Rsi { period: a }, Rsi { period: b })
            | (Atr { period: a }, Atr { period: b })
            | (Mfi { period: a }, Mfi { period: b }) => a == b,
            (
                Bollinger {
                    window: aw,
                    multiplier: am,
                },
                Bollinger {
                    window: bw,
                    multiplier: bm,
                },
            ) => aw == bw && am.to_bits() == bm.to_bits(),
            (Vwap, Vwap) | (Obv, Obv) => true,
            _ => false,
        }
    }
}

impl Eq for IndicatorRequest {}

impl Hash for IndicatorRequest {
    fn hash<H: Hasher>(&self, state: &mut H) {
        use IndicatorRequest::*;

        std::mem::discriminant(self).hash(state);

        match self {
            Sma { window } | Ema { window } => window.hash(state),
            Macd {
                fast_period,
                slow_period,
                signal_period,
            } => {
                fast_period.hash(state);
                slow_period.hash(state);
                signal_period.hash(state);
            }
            Rsi { period } | Atr { period } | Mfi { period } => period.hash(state),
            Bollinger { window, multiplier } => {
                window.hash(state);
                multiplier.to_bits().hash(state);
            }
            Vwap | Obv => {}
        }
    }
}
