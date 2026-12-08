/// 单标的回测策略在当前 K 线收盘后生成的交易信号。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signal {
    Buy,
    Sell,
    Hold,
}
