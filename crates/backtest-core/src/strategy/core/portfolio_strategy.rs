use std::collections::BTreeMap;

use crate::{
    data::Bar,
    portfolio::MultiAssetSnapshot,
};

use super::TargetWeight;

/// 多标的组合策略接口。
///
/// 每个交易日收盘后，为一个或多个标的给出目标权重。
pub trait PortfolioStrategy {
    fn on_day(
        &mut self,
        date: &str,
        bars: &BTreeMap<String, Bar>,
        portfolio: &MultiAssetSnapshot,
    ) -> Vec<TargetWeight>;
}
