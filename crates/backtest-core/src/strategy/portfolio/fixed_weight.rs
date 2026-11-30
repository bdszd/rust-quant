use super::super::core::{PortfolioStrategy, TargetWeight};
use crate::{data::Bar, portfolio::MultiAssetSnapshot};
use std::collections::BTreeMap;

/// 静态目标权重策略，适合验证组合回测和基准链路。
pub struct FixedWeightStrategy {
    weights: Vec<TargetWeight>,
}

impl FixedWeightStrategy {
    pub fn new(weights: Vec<TargetWeight>) -> Self {
        assert!(
            weights.iter().all(|weight| {
                !weight.symbol.trim().is_empty()
                    && weight.weight.is_finite()
                    && (0.0..=1.0).contains(&weight.weight)
            }),
            "目标权重必须是有限的 [0, 1] 数值，且标的代码不能为空"
        );

        let total: f64 = weights.iter().map(|weight| weight.weight).sum();
        assert!(
            total.is_finite() && total <= 1.0 + f64::EPSILON,
            "目标权重之和不能超过 100%"
        );

        Self { weights }
    }
}

impl PortfolioStrategy for FixedWeightStrategy {
    fn on_day(
        &mut self,
        _date: &str,
        _bars: &BTreeMap<String, Bar>,
        _portfolio: &MultiAssetSnapshot,
    ) -> Vec<TargetWeight> {
        self.weights.clone()
    }
}
