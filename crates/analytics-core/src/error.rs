/// 分析输入或计算过程中的错误。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnalysisError {
    InvalidConfig(&'static str),
    InvalidInitialEquity,
    InvalidEquityPoint { index: usize, reason: &'static str },
    InvalidTrade { index: usize, reason: &'static str },
    InvalidBenchmarkPoint { index: usize, reason: &'static str },
    NonFiniteCalculation(&'static str),
}

impl std::fmt::Display for AnalysisError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidConfig(reason) => write!(f, "分析配置无效：{reason}"),
            Self::InvalidInitialEquity => write!(f, "初始权益必须是有限的正数"),
            Self::InvalidEquityPoint { index, reason } => {
                write!(f, "第 {index} 个权益点无效：{reason}")
            }
            Self::InvalidTrade { index, reason } => {
                write!(f, "第 {index} 笔交易记录无效：{reason}")
            }
            Self::InvalidBenchmarkPoint { index, reason } => {
                write!(f, "第 {index} 个基准点无效：{reason}")
            }
            Self::NonFiniteCalculation(name) => write!(f, "{name} 计算结果不是有限数值"),
        }
    }
}

impl std::error::Error for AnalysisError {}
