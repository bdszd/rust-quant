use crate::{
    AnalysisConfig, AnalysisError, AnalysisInput, PerformanceReport, ReturnMetrics,
    RiskMetrics, TradeMetrics,
};

/// 对独立分析输入执行确定性绩效计算。
pub fn analyze(
    input: &AnalysisInput,
    config: AnalysisConfig,
) -> Result<PerformanceReport, AnalysisError> {
    config.validate()?;
    if !input.initial_equity.is_finite() || input.initial_equity <= 0.0 {
        return Err(AnalysisError::InvalidInitialEquity);
    }

    validate_equity_curve(&input.equity_curve)?;
    validate_trades(&input.completed_trades)?;
    if let Some(benchmark) = &input.benchmark_curve {
        validate_benchmark(benchmark, &input.equity_curve)?;
    }

    let final_equity = input.equity_curve.last()
        .map(|point| point.equity)
        .unwrap_or(input.initial_equity);
    let total_return = final_equity / input.initial_equity - 1.0;
    let periods = input.equity_curve.len();
    let annualized_return = if periods > 0 && final_equity > 0.0 {
        (final_equity / input.initial_equity)
            .powf(config.periods_per_year / periods as f64) - 1.0
    } else {
        0.0
    };
    ensure_finite("收益指标", &[total_return, annualized_return])?;

    let mut periodic_returns = Vec::with_capacity(periods);
    let mut drawdown_curve = Vec::with_capacity(periods);
    let mut previous_equity = input.initial_equity;
    let mut peak_equity = input.initial_equity;
    let mut max_drawdown: f64 = 0.0;

    for point in &input.equity_curve {
        let periodic_return = point.equity / previous_equity - 1.0;
        peak_equity = peak_equity.max(point.equity);
        let drawdown = (peak_equity - point.equity) / peak_equity;
        periodic_returns.push(periodic_return);
        drawdown_curve.push(drawdown);
        max_drawdown = max_drawdown.max(drawdown);
        previous_equity = point.equity;
    }

    let mean_return = mean(&periodic_returns);
    let variance = sample_variance(&periodic_returns, mean_return);
    let periodic_volatility = variance.sqrt();
    let annualized_volatility = periodic_volatility * config.periods_per_year.sqrt();
    let sharpe_ratio = if periodic_volatility > f64::EPSILON {
        Some((mean_return - config.risk_free_rate_per_period)
            / periodic_volatility * config.periods_per_year.sqrt())
    } else {
        None
    };

    let downside_deviation = if periodic_returns.is_empty() {
        0.0
    } else {
        let squared_shortfalls = periodic_returns.iter()
            .map(|value| (value - config.target_return_per_period).min(0.0).powi(2))
            .sum::<f64>();
        (squared_shortfalls / periodic_returns.len() as f64).sqrt()
    };
    let sortino_ratio = if downside_deviation > f64::EPSILON {
        Some((mean_return - config.target_return_per_period)
            / downside_deviation * config.periods_per_year.sqrt())
    } else {
        None
    };
    let calmar_ratio = if max_drawdown > f64::EPSILON {
        Some(annualized_return / max_drawdown)
    } else {
        None
    };
    ensure_finite(
        "风险指标",
        &[annualized_volatility]
            .into_iter()
            .chain(sharpe_ratio)
            .chain(sortino_ratio)
            .chain(calmar_ratio)
            .collect::<Vec<_>>(),
    )?;

    let trades = calculate_trade_metrics(&input.completed_trades)?;
    let (benchmark_return, excess_return) = if let Some(benchmark) = &input.benchmark_curve {
        let benchmark_final = benchmark.last()
            .map(|point| point.equity)
            .unwrap_or(input.initial_equity);
        let benchmark_return = benchmark_final / input.initial_equity - 1.0;
        ensure_finite("基准收益", &[benchmark_return])?;
        (Some(benchmark_return), Some(total_return - benchmark_return))
    } else {
        (None, None)
    };

    Ok(PerformanceReport {
        config,
        returns: ReturnMetrics {
            final_equity,
            total_return,
            annualized_return,
        },
        risk: RiskMetrics {
            max_drawdown,
            annualized_volatility,
            sharpe_ratio,
            sortino_ratio,
            calmar_ratio,
        },
        trades,
        periodic_returns,
        drawdown_curve,
        benchmark_return,
        excess_return,
    })
}

fn validate_equity_curve(curve: &[crate::EquityPoint]) -> Result<(), AnalysisError> {
    let mut previous_date: Option<&str> = None;
    for (index, point) in curve.iter().enumerate() {
        if point.date.trim().is_empty() {
            return Err(AnalysisError::InvalidEquityPoint { index, reason: "date 不能为空" });
        }
        if !point.equity.is_finite() || point.equity <= 0.0 {
            return Err(AnalysisError::InvalidEquityPoint { index, reason: "equity 必须是有限正数" });
        }
        if previous_date.is_some_and(|date| point.date.as_str() <= date) {
            return Err(AnalysisError::InvalidEquityPoint { index, reason: "日期必须严格递增且不能重复" });
        }
        previous_date = Some(&point.date);
    }
    Ok(())
}

fn validate_benchmark(
    benchmark: &[crate::EquityPoint],
    equity: &[crate::EquityPoint],
) -> Result<(), AnalysisError> {
    if benchmark.len() != equity.len() {
        return Err(AnalysisError::InvalidConfig("基准曲线长度必须与权益曲线相同"));
    }
    for (index, (base, portfolio)) in benchmark.iter().zip(equity).enumerate() {
        if base.date != portfolio.date {
            return Err(AnalysisError::InvalidBenchmarkPoint { index, reason: "日期必须与权益曲线逐点一致" });
        }
        if !base.equity.is_finite() || base.equity <= 0.0 {
            return Err(AnalysisError::InvalidBenchmarkPoint { index, reason: "equity 必须是有限正数" });
        }
    }
    Ok(())
}

fn validate_trades(trades: &[crate::TradeRecord]) -> Result<(), AnalysisError> {
    for (index, trade) in trades.iter().enumerate() {
        if trade.symbol.trim().is_empty() || trade.entry_date.trim().is_empty()
            || trade.exit_date.trim().is_empty() {
            return Err(AnalysisError::InvalidTrade { index, reason: "symbol 和交易日期不能为空" });
        }
        if trade.exit_date < trade.entry_date {
            return Err(AnalysisError::InvalidTrade { index, reason: "退出日期不能早于入场日期" });
        }
        if trade.entry_fill_count == 0 || trade.exit_fill_count == 0 {
            return Err(AnalysisError::InvalidTrade { index, reason: "完整交易必须至少包含一次买入和一次卖出成交" });
        }
        if trade.total_buy_quantity == 0 || trade.total_buy_quantity != trade.total_sell_quantity {
            return Err(AnalysisError::InvalidTrade { index, reason: "完整交易的累计买入数量必须等于累计卖出数量" });
        }
        let values = [trade.total_buy_value, trade.total_sell_value, trade.total_fees, trade.realized_pnl];
        if values.iter().any(|value| !value.is_finite())
            || trade.total_buy_value < 0.0 || trade.total_sell_value < 0.0 || trade.total_fees < 0.0 {
            return Err(AnalysisError::InvalidTrade { index, reason: "金额和盈亏必须是有限数值，成交额及手续费不能为负" });
        }
    }
    Ok(())
}

fn calculate_trade_metrics(trades: &[crate::TradeRecord]) -> Result<TradeMetrics, AnalysisError> {
    let mut winners = Vec::new();
    let mut losers = Vec::new();
    let mut breakeven_trade_count = 0usize;
    let mut total_realized_pnl = 0.0;
    for trade in trades {
        total_realized_pnl += trade.realized_pnl;
        if trade.realized_pnl > 0.0 {
            winners.push(trade.realized_pnl);
        } else if trade.realized_pnl < 0.0 {
            losers.push(trade.realized_pnl.abs());
        } else {
            breakeven_trade_count += 1;
        }
    }
    if !total_realized_pnl.is_finite() {
        return Err(AnalysisError::NonFiniteCalculation("交易盈亏合计"));
    }

    let winning_trade_count = winners.len();
    let losing_trade_count = losers.len();
    let completed_trade_count = trades.len();
    let decided_count = winning_trade_count + losing_trade_count;
    let gross_profit = winners.iter().sum::<f64>();
    let gross_loss = losers.iter().sum::<f64>();
    let average_profit = (winning_trade_count > 0)
        .then(|| gross_profit / winning_trade_count as f64);
    let average_loss = (losing_trade_count > 0)
        .then(|| -(gross_loss / losing_trade_count as f64));
    let win_rate = (decided_count > 0)
        .then(|| winning_trade_count as f64 / decided_count as f64);
    let profit_factor = (gross_loss > 0.0).then(|| gross_profit / gross_loss);
    let expectancy = if completed_trade_count > 0 {
        Some(total_realized_pnl / completed_trade_count as f64)
    } else {
        None
    };
    ensure_finite(
        "交易指标",
        &[total_realized_pnl, gross_profit, gross_loss]
            .into_iter()
            .chain(average_profit)
            .chain(average_loss)
            .chain(win_rate)
            .chain(profit_factor)
            .chain(expectancy)
            .collect::<Vec<_>>(),
    )?;

    Ok(TradeMetrics {
        completed_trade_count,
        winning_trade_count,
        losing_trade_count,
        breakeven_trade_count,
        win_rate,
        average_profit,
        average_loss,
        profit_factor,
        expectancy,
        total_realized_pnl,
    })
}

fn mean(values: &[f64]) -> f64 {
    if values.is_empty() { 0.0 } else { values.iter().sum::<f64>() / values.len() as f64 }
}

fn sample_variance(values: &[f64], average: f64) -> f64 {
    if values.len() < 2 {
        0.0
    } else {
        values.iter().map(|value| (value - average).powi(2)).sum::<f64>()
            / (values.len() - 1) as f64
    }
}

fn ensure_finite(name: &'static str, values: &[f64]) -> Result<(), AnalysisError> {
    if values.iter().all(|value| value.is_finite()) {
        Ok(())
    } else {
        Err(AnalysisError::NonFiniteCalculation(name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{EquityPoint, TradeRecord};

    fn point(date: &str, equity: f64) -> EquityPoint {
        EquityPoint { date: date.into(), equity }
    }

    fn trade(pnl: f64) -> TradeRecord {
        TradeRecord {
            symbol: "AAA".into(),
            entry_date: "2025-01-02".into(),
            exit_date: "2025-01-06".into(),
            entry_fill_count: 2,
            exit_fill_count: 2,
            total_buy_quantity: 200,
            total_sell_quantity: 200,
            total_buy_value: 2_000.0,
            total_sell_value: 2_000.0 + pnl,
            total_fees: 2.0,
            realized_pnl: pnl,
        }
    }

    #[test]
    fn calculates_returns_volatility_and_drawdown_from_equity_curve() {
        let input = AnalysisInput {
            initial_equity: 1_000.0,
            equity_curve: vec![point("2025-01-02", 1_100.0), point("2025-01-03", 990.0)],
            completed_trades: vec![],
            benchmark_curve: None,
        };
        let report = analyze(&input, AnalysisConfig::default()).unwrap();
        assert!((report.returns.total_return + 0.01).abs() < 1e-12);
        assert!((report.risk.max_drawdown - 0.1).abs() < 1e-12);
        assert_eq!(report.periodic_returns.len(), 2);
        assert_eq!(report.drawdown_curve.len(), 2);
    }

    #[test]
    fn zero_volatility_and_zero_drawdown_are_undefined_ratios() {
        let input = AnalysisInput {
            initial_equity: 1_000.0,
            equity_curve: vec![point("2025-01-02", 1_000.0), point("2025-01-03", 1_000.0)],
            completed_trades: vec![],
            benchmark_curve: None,
        };
        let report = analyze(&input, AnalysisConfig::default()).unwrap();
        assert_eq!(report.risk.sharpe_ratio, None);
        assert_eq!(report.risk.sortino_ratio, None);
        assert_eq!(report.risk.calmar_ratio, None);
    }

    #[test]
    fn trade_statistics_use_completed_trade_records_only() {
        let input = AnalysisInput {
            initial_equity: 1_000.0,
            equity_curve: vec![],
            completed_trades: vec![trade(100.0), trade(-40.0), trade(0.0)],
            benchmark_curve: None,
        };
        let report = analyze(&input, AnalysisConfig::default()).unwrap();
        assert_eq!(report.trades.completed_trade_count, 3);
        assert_eq!(report.trades.winning_trade_count, 1);
        assert_eq!(report.trades.losing_trade_count, 1);
        assert_eq!(report.trades.breakeven_trade_count, 1);
        assert_eq!(report.trades.win_rate, Some(0.5));
        assert_eq!(report.trades.profit_factor, Some(2.5));
        assert_eq!(report.trades.expectancy, Some(20.0));
    }

    #[test]
    fn profit_factor_is_undefined_when_there_are_no_losses() {
        let input = AnalysisInput {
            initial_equity: 1_000.0,
            equity_curve: vec![],
            completed_trades: vec![trade(100.0)],
            benchmark_curve: None,
        };
        let report = analyze(&input, AnalysisConfig::default()).unwrap();
        assert_eq!(report.trades.profit_factor, None);
    }

    #[test]
    fn benchmark_must_be_date_aligned() {
        let input = AnalysisInput {
            initial_equity: 1_000.0,
            equity_curve: vec![point("2025-01-02", 1_100.0)],
            completed_trades: vec![],
            benchmark_curve: Some(vec![point("2025-01-03", 1_050.0)]),
        };
        assert!(analyze(&input, AnalysisConfig::default()).is_err());
    }

    #[test]
    fn rejects_non_increasing_equity_dates() {
        let input = AnalysisInput {
            initial_equity: 1_000.0,
            equity_curve: vec![point("2025-01-03", 1_010.0), point("2025-01-03", 1_020.0)],
            completed_trades: vec![],
            benchmark_curve: None,
        };
        assert!(analyze(&input, AnalysisConfig::default()).is_err());
    }
}
