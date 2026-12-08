/// 组合策略为单个标的给出的目标资产权重。
#[derive(Debug, Clone, PartialEq)]
pub struct TargetWeight {
    pub symbol: String,
    pub weight: f64,
}
