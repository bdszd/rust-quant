use crate::{
    AnalysisConfig, AnalysisError, AnalysisInput, PerformanceReport, ReturnMetrics, RiskMetrics,
    TradeMetrics,
};

/// 对独立分析输入执行确定性绩效计算。
pub fn analyze(
    input: &AnalysisInput,
    config: AnalysisConfig,
) -> Result<PerformanceReport, AnalysisError> {
    config.validate()?;
    validate_positive_finite(input.initial_equity, AnalysisError::InvalidInitialEquity)?;

    validate_equity_curve(&input.equity_curve)?;
    validate_trades(&input.completed_trades)?;
    if let Some(benchmark) = &input.benchmark {
        validate_positive_finite(
            benchmark.initial_value,
            AnalysisError::InvalidConfig("benchmark.initial_value 必须是有限正数"),
        )?;
        validate_equity_curve(&benchmark.equity_curve)?;
        validate_aligned_curves(&input.equity_curve, &benchmark.equity_curve)?;
    }

    let final_equity = input
        .equity_curve
        .last()
        .map(|point| point.equity)
        .unwrap_or(input.initial_equity);
    let total_return = final_equity / input.initial_equity - 1.0;
    let periods = input.equity_curve.len();
    let annualized_return = if periods == 0 {
        0.0
    } else {
        (final_equity / input.initial_equity).powf(config.periods_per_year / periods as f64) - 1.0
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
    let periodic_volatility = sample_variance(&periodic_returns, mean_return).sqrt();
    let annualized_volatility = periodic_volatility * config.periods_per_year.sqrt();
    let sharpe_ratio = (periodic_volatility > f64::EPSILON).then(|| {
        (mean_return - config.risk_free_rate_per_period) / periodic_volatility
            * config.periods_per_year.sqrt()
    });

    // Downside deviation 使用全部周期数作为分母；未低于目标收益的周期贡献 0。
    let downside_deviation = if periodic_returns.is_empty() {
        0.0
    } else {
        let squared_shortfalls = periodic_returns
            .iter()
            .map(|value| (value - config.target_return_per_period).min(0.0).powi(2))
            .sum::<f64>();
        (squared_shortfalls / periodic_returns.len() as f64).sqrt()
    };
    let sortino_ratio = (downside_deviation > f64::EPSILON).then(|| {
        (mean_return - config.target_return_per_period) / downside_deviation
            * config.periods_per_year.sqrt()
    });
    let calmar_ratio = (max_drawdown > f64::EPSILON)
        .then_some(annualized_return / max_drawdown);

    ensure_finite(
        "风险指标",
        &[
            annualized_volatility,
            sharpe_ratio.unwrap_or(0.0),
            sortino_ratio.unwrap_or(0.0),
            calmar_ratio.unwrap_or(0.0),
        ],
    )?;

    let trades = calculate_trade_metrics(&input.completed_trades)?;
    let (benchmark_return, excess_return) = if let Some(benchmark) = &input.benchmark {
        let benchmark_final = benchmark
            .equity_curve
            .last()
            .map(|point| point.equity)
            .unwrap_or(benchmark.initial_value);
        let benchmark_return = benchmark_final / benchmark.initial_value - 1.0;
        ensure_finite("基准收益", &[benchmark_return])?;
        (
            Some(benchmark_return),
            Some(total_return - benchmark_return),
        )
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

fn validate_positive_finite(
    value: f64,
    error: AnalysisError,
) -> Result<(), AnalysisError> {
    if value.is_finite() && value > 0.0 {
        Ok(())
    } else {
        Err(error)
    }
}

fn validate_equity_curve(curve: &[crate::EquityPoint]) -> Result<(), AnalysisError> {
    let mut previous_date: Option<&str> = None;
    for (index, point) in curve.iter().enumerate() {
        if !is_valid_date(&point.date) {
            return Err(AnalysisError::InvalidEquityPoint {
                index,
                reason: "date 必须是有效的 YYYY-MM-DD 日期",
            });
        }
        if !point.equity.is_finite() || point.equity <= 0.0 {
            return Err(AnalysisError::InvalidEquityPoint {
                index,
                reason: "equity 必须是有限正数",
            });
        }
        if previous_date.is_some_and(|date| point.date.as_str() <= date) {
            return Err(AnalysisError::InvalidEquityPoint {
                index,
                reason: "日期必须严格递增且不能重复",
            });
        }
        previous_date = Some(&point.date);
    }
    Ok(())
}

fn validate_aligned_curves(
    portfolio: &[crate::EquityPoint],
    benchmark: &[crate::EquityPoint],
) -> Result<(), AnalysisError> {
    if portfolio.len() != benchmark.len() {
        return Err(AnalysisError::InvalidConfig(
            "基准曲线长度必须与权益曲线相同",
        ));
    }
    for (index, (portfolio_point, benchmark_point)) in
        portfolio.iter().zip(benchmark).enumerate()
    {
        if portfolio_point.date != benchmark_point.date {
            return Err(AnalysisError::InvalidBenchmarkPoint {
                index,
                reason: "日期必须与权益曲线逐点一致",
            });
        }
    }
    Ok(())
}

fn validate_trades(trades: &[crate::TradeRecord]) -> Result<(), AnalysisError> {
    for (index, trade) in trades.iter().enumerate() {
        if trade.symbol.trim().is_empty() {
            return Err(AnalysisError::InvalidTrade {
                index,
                reason: "symbol 不能为空",
            });
        }
        if !is_valid_date(&trade.entry_date) || !is_valid_date(&trade.exit_date) {
            return Err(AnalysisError::InvalidTrade {
                index,
                reason: "交易日期必须是有效的 YYYY-MM-DD 日期",
            });
        }
        if trade.exit_date < trade.entry_date {
            return Err(AnalysisError::InvalidTrade {
                index,
                reason: "退出日期不能早于入场日期",
            });
        }
        if trade.entry_fill_count == 0 || trade.exit_fill_count == 0 {
            return Err(AnalysisError::InvalidTrade {
                index,
                reason: "完整交易必须至少包含一次买入和一次卖出成交",
            });
        }
        if trade.total_buy_quantity == 0
            || trade.total_buy_quantity != trade.total_sell_quantity
        {
            return Err(AnalysisError::InvalidTrade {
                index,
                reason: "完整交易的累计买入数量必须等于累计卖出数量",
            });
        }
        let values = [
            trade.total_buy_value,
            trade.total_sell_value,
            trade.total_fees,
            trade.realized_pnl,
        ];
        if values.iter().any(|value| !value.is_finite())
            || trade.total_buy_value < 0.0
            || trade.total_sell_value < 0.0
            || trade.total_fees < 0.0
        {
            return Err(AnalysisError::InvalidTrade {
                index,
                reason: "金额和盈亏必须是有限数值，成交额及手续费不能为负",
            });
        }
        let expected_pnl =
            trade.total_sell_value - trade.total_buy_value - trade.total_fees;
        let tolerance = 1e-8
            * trade
                .total_buy_value
                .abs()
                .max(trade.total_sell_value.abs())
                .max(trade.total_fees.abs())
                .max(1.0);
        if (trade.realized_pnl - expected_pnl).abs() > tolerance {
            return Err(AnalysisError::InvalidTrade {
                index,
                reason: "已实现盈亏与买卖成交额、累计手续费不一致",
            });
        }
    }
    Ok(())
}

fn is_valid_date(date: &str) -> bool {
    let bytes = date.as_bytes();
    if bytes.len() != 10
        || bytes[4] != b'-'
        || bytes[7] != b'-'
        || !bytes[..4].iter().all(u8::is_ascii_digit)
        || !bytes[5..7].iter().all(u8::is_ascii_digit)
        || !bytes[8..10].iter().all(u8::is_ascii_digit)
    {
        return false;
    }

    let Ok(year) = date[0..4].parse::<u32>() else {
        return false;
    };
    let Ok(month) = date[5..7].parse::<u32>() else {
        return false;
    };
    let Ok(day) = date[8..10].parse::<u32>() else {
        return false;
    };

    let days_in_month = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if year % 400 == 0 || (year % 4 == 0 && year % 100 != 0) => 29,
        2 => 28,
        _ => return false,
    };
    day > 0 && day <= days_in_month
}

fn calculate_trade_metrics(
    trades: &[crate::TradeRecord],
) -> Result<TradeMetrics, AnalysisError> {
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

    let winning_trade_count = winners.len();
    let losing_trade_count = losers.len();
    let completed_trade_count = trades.len();
    let decided_count = winning_trade_count + losing_trade_count;
    let gross_profit = winners.iter().sum::<f64>();
    let gross_loss = losers.iter().sum::<f64>();
    let average_profit =
        (winning_trade_count > 0).then(|| gross_profit / winning_trade_count as f64);
    let average_loss =
        (losing_trade_count > 0).then(|| -(gross_loss / losing_trade_count as f64));
    let win_rate =
        (decided_count > 0).then(|| winning_trade_count as f64 / decided_count as f64);
    let profit_factor = (gross_loss > 0.0).then(|| gross_profit / gross_loss);
    let expectancy = (completed_trade_count > 0)
        .then(|| total_realized_pnl / completed_trade_count as f64);

    ensure_finite(
        "交易指标",
        &[
            total_realized_pnl,
            gross_profit,
            gross_loss,
            average_profit.unwrap_or(0.0),
            average_loss.unwrap_or(0.0),
            win_rate.unwrap_or(0.0),
            profit_factor.unwrap_or(0.0),
            expectancy.unwrap_or(0.0),
        ],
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
    if values.is_empty() {
        0.0
    } else {
        values.iter().sum::<f64>() / values.len() as f64
    }
}

fn sample_variance(values: &[f64], average: f64) -> f64 {
    if values.len() < 2 {
        0.0
    } else {
        values
            .iter()
            .map(|value| (value - average).powi(2))
            .sum::<f64>()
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
    use crate::{BenchmarkInput, EquityPoint, TradeRecord};

    fn point(date: &str, equity: f64) -> EquityPoint {
        EquityPoint {
            date: date.into(),
            equity,
        }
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

    fn empty_input() -> AnalysisInput {
        AnalysisInput {
            initial_equity: 1_000.0,
            equity_curve: vec![],
            completed_trades: vec![],
            benchmark: None,
        }
    }

    #[test]
    fn calculates_returns_volatility_and_drawdown_from_equity_curve() {
        let input = AnalysisInput {
            equity_curve: vec![point("2025-01-02", 1_100.0), point("2025-01-03", 990.0)],
            ..empty_input()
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
            equity_curve: vec![point("2025-01-02", 1_000.0), point("2025-01-03", 1_000.0)],
            ..empty_input()
        };
        let report = analyze(&input, AnalysisConfig::default()).unwrap();
        assert_eq!(report.risk.sharpe_ratio, None);
        assert_eq!(report.risk.sortino_ratio, None);
        assert_eq!(report.risk.calmar_ratio, None);
    }

    #[test]
    fn trade_statistics_use_completed_trade_records_only() {
        let input = AnalysisInput {
            completed_trades: vec![trade(100.0), trade(-40.0), trade(0.0)],
            ..empty_input()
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
            completed_trades: vec![trade(100.0)],
            ..empty_input()
        };
        let report = analyze(&input, AnalysisConfig::default()).unwrap();
        assert_eq!(report.trades.profit_factor, None);
    }

    #[test]
    fn benchmark_return_is_normalized_by_its_own_initial_value() {
        let input = AnalysisInput {
            equity_curve: vec![point("2025-01-02", 1_100.0)],
            benchmark: Some(BenchmarkInput {
                initial_value: 100.0,
                equity_curve: vec![point("2025-01-02", 105.0)],
            }),
            ..empty_input()
        };
        let report = analyze(&input, AnalysisConfig::default()).unwrap();
        assert_eq!(report.benchmark_return, Some(0.05));
        assert!((report.excess_return.unwrap() - 0.05).abs() < 1e-12);
    }

    #[test]
    fn benchmark_must_be_date_aligned() {
        let input = AnalysisInput {
            equity_curve: vec![point("2025-01-02", 1_100.0)],
            benchmark: Some(BenchmarkInput {
                initial_value: 100.0,
                equity_curve: vec![point("2025-01-03", 105.0)],
            }),
            ..empty_input()
        };
        assert!(analyze(&input, AnalysisConfig::default()).is_err());
    }

    #[test]
    fn rejects_non_increasing_equity_dates() {
        let input = AnalysisInput {
            equity_curve: vec![point("2025-01-03", 1_010.0), point("2025-01-03", 1_020.0)],
            ..empty_input()
        };
        assert!(analyze(&input, AnalysisConfig::default()).is_err());
    }


    #[test]
    fn rejects_trade_records_with_inconsistent_realized_pnl() {
        let mut invalid = trade(100.0);
        invalid.realized_pnl = 99.0;
        let input = AnalysisInput {
            completed_trades: vec![invalid],
            ..empty_input()
        };
        assert!(matches!(
            analyze(&input, AnalysisConfig::default()),
            Err(AnalysisError::InvalidTrade { .. })
        ));
    }

    #[test]
    fn rejects_invalid_calendar_dates_in_equity_curve() {
        let input = AnalysisInput {
            equity_curve: vec![point("2025-02-29", 1_010.0)],
            ..empty_input()
        };
        assert!(matches!(
            analyze(&input, AnalysisConfig::default()),
            Err(AnalysisError::InvalidEquityPoint { .. })
        ));
    }

    #[test]
    fn risk_free_rate_and_target_return_are_explicit_inputs() {
        let input = AnalysisInput {
            equity_curve: vec![
                point("2025-01-02", 1_010.0),
                point("2025-01-03", 1_000.0),
                point("2025-01-06", 1_020.0),
            ],
            ..empty_input()
        };
        let config = AnalysisConfig {
            periods_per_year: 252.0,
            risk_free_rate_per_period: 0.001,
            target_return_per_period: 0.001,
        };
        let report = analyze(&input, config).unwrap();
        assert!(report.risk.sharpe_ratio.is_some());
        assert!(report.risk.sortino_ratio.is_some());
    }
}
