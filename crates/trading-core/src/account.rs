use std::collections::BTreeMap;

use crate::error::AccountError;
use crate::fill::Fill;
use crate::order::Side;
use crate::position::Position;
use crate::transaction::{CompletedTrade, OpenTrade};

/// 交易账户：拥有现金、持仓、成交后的账户状态以及交易周期记录。
/// 不负责读取行情、计算组合收益率或生成回测快照。
#[derive(Debug, Clone)]
pub struct Account {
    cash: f64,
    positions: BTreeMap<String, Position>,
    open_trades: BTreeMap<String, OpenTrade>,
    completed_trades: Vec<CompletedTrade>,
    last_fill_date: Option<String>,
    trading_day: Option<String>,
}

impl Account {
    pub fn new(initial_cash: f64) -> Result<Self, AccountError> {
        if !initial_cash.is_finite() || initial_cash <= 0.0 {
            return Err(AccountError::InvalidInitialCash);
        }
        Ok(Self {
            cash: initial_cash,
            positions: BTreeMap::new(),
            open_trades: BTreeMap::new(),
            completed_trades: Vec::new(),
            last_fill_date: None,
            trading_day: None,
        })
    }

    pub fn cash(&self) -> f64 {
        self.cash
    }

    pub fn positions(&self) -> &BTreeMap<String, Position> {
        &self.positions
    }

    pub fn position(&self, symbol: &str) -> Option<&Position> {
        self.positions.get(symbol)
    }

    pub fn open_trades(&self) -> &BTreeMap<String, OpenTrade> {
        &self.open_trades
    }

    pub fn completed_trades(&self) -> &[CompletedTrade] {
        &self.completed_trades
    }

    /// 开始指定交易日。重复开始同一天是幂等操作，只有进入更晚的交易日
    /// 才会释放此前买入的可卖数量。
    pub fn begin_day(&mut self, date: &str) -> Result<(), AccountError> {
        crate::fill::validate_date(date).map_err(AccountError::InvalidFill)?;

        if let Some(current) = &self.trading_day {
            if date < current {
                return Err(AccountError::OutOfOrderTradingDay {
                    previous: current.clone(),
                    current: date.to_string(),
                });
            }
            if date == current {
                return Ok(());
            }
        }

        for position in self.positions.values_mut() {
            position.sellable_quantity = position.quantity;
            position.bought_today = 0;
        }
        self.trading_day = Some(date.to_string());
        Ok(())
    }

    /// 只接受有限正数价格；忽略无效价格，不污染账户估值状态。
    pub fn update_prices(&mut self, prices: &BTreeMap<String, f64>) {
        for (symbol, price) in prices {
            if price.is_finite() && *price > 0.0 {
                if let Some(position) = self.positions.get_mut(symbol)
                    && (*price * position.quantity as f64).is_finite()
                {
                    position.last_price = Some(*price);
                }
            }
        }
    }

    /// 以成交记录作为唯一账户变更入口。
    ///
    /// 先在局部变量中完成计算和校验，再一次性提交账户状态，
    /// 因而任何返回错误的路径都不会留下部分现金、持仓或交易周期更新。
    pub fn apply_fill(&mut self, fill: &Fill) -> Result<(), AccountError> {
        fill.validate().map_err(AccountError::InvalidFill)?;
        if let Some(trading_day) = &self.trading_day
            && fill.date != *trading_day
        {
            return Err(AccountError::FillDateMismatch {
                trading_day: trading_day.clone(),
                fill_date: fill.date.clone(),
            });
        }
        if let Some(previous) = &self.last_fill_date
            && fill.date < *previous
        {
            return Err(AccountError::OutOfOrderFillDate {
                previous: previous.clone(),
                current: fill.date.clone(),
            });
        }
        self.apply_fill_inner(fill)?;
        self.trading_day = Some(fill.date.clone());
        self.last_fill_date = Some(fill.date.clone());
        Ok(())
    }

    fn apply_fill_inner(&mut self, fill: &Fill) -> Result<(), AccountError> {
        let amount = fill.quantity as f64 * fill.price;
        if !amount.is_finite() {
            return Err(AccountError::InvalidAmount);
        }
        match fill.side {
            Side::Buy => self.apply_buy(fill, amount),
            Side::Sell => self.apply_sell(fill, amount),
        }
    }

    fn apply_buy(&mut self, fill: &Fill, amount: f64) -> Result<(), AccountError> {
        let total_cost = amount + fill.fee;
        let new_cash = self.cash - total_cost;
        if !total_cost.is_finite() || !new_cash.is_finite() {
            return Err(AccountError::InvalidAmount);
        }
        if total_cost > self.cash + f64::EPSILON {
            return Err(AccountError::InsufficientCash);
        }

        let mut position = self
            .positions
            .get(&fill.symbol)
            .cloned()
            .unwrap_or_else(|| Position::new(fill.symbol.clone()));
        let quantity = position
            .quantity
            .checked_add(fill.quantity)
            .ok_or(AccountError::QuantityOverflow)?;
        let bought_today = position
            .bought_today
            .checked_add(fill.quantity)
            .ok_or(AccountError::QuantityOverflow)?;
        let old_cost = position.average_cost * position.quantity as f64;
        let combined_cost = old_cost + total_cost;
        let average_cost = combined_cost / quantity as f64;
        if !old_cost.is_finite() || !combined_cost.is_finite() || !average_cost.is_finite() {
            return Err(AccountError::InvalidAmount);
        }

        let mut trade = self
            .open_trades
            .get(&fill.symbol)
            .cloned()
            .unwrap_or_else(|| OpenTrade {
                symbol: fill.symbol.clone(),
                entry_date: fill.date.clone(),
                entry_fill_count: 0,
                exit_fill_count: 0,
                total_buy_quantity: 0,
                total_sell_quantity: 0,
                total_buy_value: 0.0,
                total_sell_value: 0.0,
                total_fees: 0.0,
                realized_pnl: 0.0,
            });
        trade.entry_fill_count = trade
            .entry_fill_count
            .checked_add(1)
            .ok_or(AccountError::QuantityOverflow)?;
        trade.total_buy_quantity = trade
            .total_buy_quantity
            .checked_add(fill.quantity)
            .ok_or(AccountError::QuantityOverflow)?;
        trade.total_buy_value += amount;
        trade.total_fees += fill.fee;
        if !trade.total_buy_value.is_finite() || !trade.total_fees.is_finite() {
            return Err(AccountError::InvalidAmount);
        }

        position.quantity = quantity;
        position.bought_today = bought_today;
        position.average_cost = average_cost;
        position.last_price = Some(fill.price);

        self.cash = new_cash;
        self.positions.insert(fill.symbol.clone(), position);
        self.open_trades.insert(fill.symbol.clone(), trade);
        Ok(())
    }

    fn apply_sell(&mut self, fill: &Fill, amount: f64) -> Result<(), AccountError> {
        let mut position = self
            .positions
            .get(&fill.symbol)
            .cloned()
            .ok_or_else(|| AccountError::PositionNotFound(fill.symbol.clone()))?;
        if fill.quantity > position.sellable_quantity {
            return Err(AccountError::InsufficientSellableQuantity {
                symbol: fill.symbol.clone(),
                requested: fill.quantity,
                available: position.sellable_quantity,
            });
        }

        let proceeds = amount - fill.fee;
        let allocated_cost = position.average_cost * fill.quantity as f64;
        let realized_pnl = proceeds - allocated_cost;
        let new_cash = self.cash + proceeds;
        let position_realized_pnl = position.realized_pnl + realized_pnl;
        if !proceeds.is_finite()
            || proceeds < 0.0
            || !allocated_cost.is_finite()
            || !realized_pnl.is_finite()
            || !new_cash.is_finite()
            || !position_realized_pnl.is_finite()
        {
            return Err(AccountError::InvalidAmount);
        }

        let mut trade = self
            .open_trades
            .get(&fill.symbol)
            .cloned()
            .ok_or_else(|| AccountError::PositionNotFound(fill.symbol.clone()))?;
        trade.exit_fill_count = trade
            .exit_fill_count
            .checked_add(1)
            .ok_or(AccountError::QuantityOverflow)?;
        trade.total_sell_quantity = trade
            .total_sell_quantity
            .checked_add(fill.quantity)
            .ok_or(AccountError::QuantityOverflow)?;
        trade.total_sell_value += amount;
        trade.total_fees += fill.fee;
        trade.realized_pnl += realized_pnl;
        if !trade.total_sell_value.is_finite()
            || !trade.total_fees.is_finite()
            || !trade.realized_pnl.is_finite()
        {
            return Err(AccountError::InvalidAmount);
        }

        position.realized_pnl = position_realized_pnl;
        position.quantity -= fill.quantity;
        position.sellable_quantity -= fill.quantity;
        if position.quantity == 0 {
            if trade.total_sell_quantity != trade.total_buy_quantity {
                return Err(AccountError::InvalidAmount);
            }
            position.average_cost = 0.0;
            position.last_price = None;
            self.completed_trades.push(CompletedTrade {
                symbol: trade.symbol,
                entry_date: trade.entry_date,
                exit_date: fill.date.clone(),
                entry_fill_count: trade.entry_fill_count,
                exit_fill_count: trade.exit_fill_count,
                total_buy_quantity: trade.total_buy_quantity,
                total_sell_quantity: trade.total_sell_quantity,
                total_buy_value: trade.total_buy_value,
                total_sell_value: trade.total_sell_value,
                total_fees: trade.total_fees,
                realized_pnl: trade.realized_pnl,
            });
            self.open_trades.remove(&fill.symbol);
        } else {
            self.open_trades.insert(fill.symbol.clone(), trade);
        }

        self.cash = new_cash;
        self.positions.insert(fill.symbol.clone(), position);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fill(symbol: &str, side: Side, date: &str, quantity: u64, price: f64, fee: f64) -> Fill {
        Fill {
            order_id: 1,
            date: date.into(),
            symbol: symbol.into(),
            side,
            quantity,
            price,
            fee,
        }
    }

    #[test]
    fn account_applies_fill_and_enforces_t_plus_one() {
        let mut account = Account::new(10_000.0).unwrap();
        account
            .apply_fill(&fill("AAA", Side::Buy, "2025-01-02", 100, 10.0, 5.0))
            .unwrap();
        let position = account.position("AAA").unwrap();
        assert_eq!(position.quantity, 100);
        assert_eq!(position.sellable_quantity, 0);
        assert_eq!(position.bought_today, 100);
        assert_eq!(account.cash(), 8_995.0);
        assert!(matches!(
            account.apply_fill(&fill("AAA", Side::Sell, "2025-01-02", 100, 11.0, 0.0)),
            Err(AccountError::InsufficientSellableQuantity { .. })
        ));
        account.begin_day("2025-01-03").unwrap();
        account
            .apply_fill(&fill("AAA", Side::Sell, "2025-01-03", 100, 11.0, 0.0))
            .unwrap();
        assert_eq!(account.position("AAA").unwrap().quantity, 0);
        assert_eq!(account.cash(), 10_095.0);
        assert_eq!(account.completed_trades().len(), 1);
    }

    #[test]
    fn failed_buy_does_not_change_account_state() {
        let mut account = Account::new(100.0).unwrap();
        let before = account.clone();
        assert_eq!(
            account.apply_fill(&fill("AAA", Side::Buy, "2025-01-02", 100, 10.0, 1.0)),
            Err(AccountError::InsufficientCash)
        );
        assert_eq!(account.cash(), before.cash());
        assert!(account.position("AAA").is_none());
        assert!(account.open_trades().is_empty());
        assert!(account.completed_trades().is_empty());
    }

    #[test]
    fn partial_exit_reentry_and_final_exit_form_one_trade_cycle() {
        let mut account = Account::new(20_000.0).unwrap();
        account
            .apply_fill(&fill("AAA", Side::Buy, "2025-01-02", 100, 10.0, 1.0))
            .unwrap();
        account.begin_day("2025-01-03").unwrap();
        account
            .apply_fill(&fill("AAA", Side::Buy, "2025-01-03", 100, 12.0, 1.0))
            .unwrap();
        account.begin_day("2025-01-06").unwrap();
        account
            .apply_fill(&fill("AAA", Side::Sell, "2025-01-06", 50, 14.0, 1.0))
            .unwrap();
        assert!(account.completed_trades().is_empty());
        assert_eq!(account.open_trades()["AAA"].total_buy_quantity, 200);
        assert_eq!(account.open_trades()["AAA"].total_sell_quantity, 50);

        account.begin_day("2025-01-07").unwrap();
        account
            .apply_fill(&fill("AAA", Side::Buy, "2025-01-07", 50, 11.0, 1.0))
            .unwrap();
        account.begin_day("2025-01-08").unwrap();
        account
            .apply_fill(&fill("AAA", Side::Sell, "2025-01-08", 100, 13.0, 1.0))
            .unwrap();
        account.begin_day("2025-01-09").unwrap();
        account
            .apply_fill(&fill("AAA", Side::Sell, "2025-01-09", 100, 13.0, 1.0))
            .unwrap();

        assert!(account.open_trades().is_empty());
        assert_eq!(account.completed_trades().len(), 1);
        let completed = &account.completed_trades()[0];
        assert_eq!(completed.entry_date, "2025-01-02");
        assert_eq!(completed.exit_date, "2025-01-09");
        assert_eq!(completed.entry_fill_count, 3);
        assert_eq!(completed.exit_fill_count, 3);
        assert_eq!(completed.total_buy_quantity, 250);
        assert_eq!(completed.total_sell_quantity, 250);
        assert_eq!(completed.total_buy_value, 2_750.0);
        assert_eq!(completed.total_sell_value, 3_300.0);
        assert_eq!(completed.total_fees, 6.0);
        assert!((completed.realized_pnl - 544.0).abs() < 1e-9);
        assert!(
            (completed.realized_pnl - account.position("AAA").unwrap().realized_pnl).abs() < 1e-9
        );
    }

    #[test]
    fn a_new_cycle_starts_after_the_previous_cycle_is_closed() {
        let mut account = Account::new(10_000.0).unwrap();
        account
            .apply_fill(&fill("AAA", Side::Buy, "2025-01-02", 100, 10.0, 0.0))
            .unwrap();
        account.begin_day("2025-01-03").unwrap();
        account
            .apply_fill(&fill("AAA", Side::Sell, "2025-01-03", 100, 11.0, 0.0))
            .unwrap();
        account.begin_day("2025-01-06").unwrap();
        account
            .apply_fill(&fill("AAA", Side::Buy, "2025-01-06", 100, 12.0, 0.0))
            .unwrap();
        assert_eq!(account.completed_trades().len(), 1);
        assert_eq!(account.open_trades()["AAA"].entry_date, "2025-01-06");
    }

    #[test]
    fn beginning_the_same_day_twice_does_not_unlock_same_day_buys() {
        let mut account = Account::new(10_000.0).unwrap();
        account.begin_day("2025-01-02").unwrap();
        account
            .apply_fill(&fill("AAA", Side::Buy, "2025-01-02", 100, 10.0, 0.0))
            .unwrap();

        account.begin_day("2025-01-02").unwrap();

        assert_eq!(account.position("AAA").unwrap().sellable_quantity, 0);
        assert_eq!(
            account.apply_fill(&fill("AAA", Side::Sell, "2025-01-02", 100, 11.0, 0.0)),
            Err(AccountError::InsufficientSellableQuantity {
                symbol: "AAA".into(),
                requested: 100,
                available: 0,
            })
        );
    }

    #[test]
    fn advancing_trading_day_unlocks_prior_day_buys_exactly_once() {
        let mut account = Account::new(10_000.0).unwrap();
        account.begin_day("2025-01-02").unwrap();
        account
            .apply_fill(&fill("AAA", Side::Buy, "2025-01-02", 100, 10.0, 0.0))
            .unwrap();

        account.begin_day("2025-01-03").unwrap();
        assert_eq!(account.position("AAA").unwrap().sellable_quantity, 100);
        account.begin_day("2025-01-03").unwrap();
        assert_eq!(account.position("AAA").unwrap().sellable_quantity, 100);
    }

    #[test]
    fn rejects_fills_not_matching_the_current_trading_day() {
        let mut account = Account::new(10_000.0).unwrap();
        account.begin_day("2025-01-03").unwrap();
        let before = account.clone();

        assert_eq!(
            account.apply_fill(&fill("AAA", Side::Buy, "2025-01-02", 100, 10.0, 0.0)),
            Err(AccountError::FillDateMismatch {
                trading_day: "2025-01-03".into(),
                fill_date: "2025-01-02".into(),
            })
        );
        assert_eq!(account.cash(), before.cash());
        assert!(account.positions().is_empty());
    }

    #[test]
    fn rejects_trading_day_regression() {
        let mut account = Account::new(10_000.0).unwrap();
        account.begin_day("2025-01-03").unwrap();
        assert_eq!(
            account.begin_day("2025-01-02"),
            Err(AccountError::OutOfOrderTradingDay {
                previous: "2025-01-03".into(),
                current: "2025-01-02".into(),
            })
        );
    }

    #[test]
    fn rejects_out_of_order_fill_dates_without_changing_state() {
        let mut account = Account::new(10_000.0).unwrap();
        account
            .apply_fill(&fill("AAA", Side::Buy, "2025-01-03", 100, 10.0, 0.0))
            .unwrap();
        let before = account.clone();

        assert_eq!(
            account.apply_fill(&fill("BBB", Side::Buy, "2025-01-02", 100, 10.0, 0.0)),
            Err(AccountError::OutOfOrderFillDate {
                previous: "2025-01-03".into(),
                current: "2025-01-02".into(),
            })
        );
        assert_eq!(account.cash(), before.cash());
        assert_eq!(account.positions().len(), before.positions().len());
        assert_eq!(account.open_trades(), before.open_trades());
    }

    #[test]
    fn ignores_price_updates_that_overflow_position_market_value() {
        let mut account = Account::new(10_000.0).unwrap();
        account
            .apply_fill(&fill("AAA", Side::Buy, "2025-01-02", 100, 10.0, 0.0))
            .unwrap();

        let mut prices = BTreeMap::new();
        prices.insert("AAA".to_string(), f64::MAX);

        account.update_prices(&prices);

        assert_eq!(account.position("AAA").unwrap().last_price, Some(10.0));
        assert!(account.position("AAA").unwrap().market_value().is_finite());
    }

    #[test]
    fn price_updates_do_not_create_positions() {
        let mut account = Account::new(10_000.0).unwrap();
        let mut prices = BTreeMap::new();
        prices.insert("AAA".to_string(), 12.0);

        account.update_prices(&prices);

        assert!(account.position("AAA").is_none());
    }

    #[test]
    fn failed_sell_does_not_change_account_state() {
        let mut account = Account::new(10_000.0).unwrap();
        account
            .apply_fill(&fill("AAA", Side::Buy, "2025-01-02", 100, 10.0, 0.0))
            .unwrap();
        account.begin_day("2025-01-03").unwrap();
        let before = account.clone();
        assert!(
            account
                .apply_fill(&fill("AAA", Side::Sell, "2025-01-03", 200, 11.0, 0.0))
                .is_err()
        );
        assert_eq!(account.cash(), before.cash());
        assert_eq!(account.position("AAA").unwrap().quantity, 100);
        assert_eq!(account.open_trades(), before.open_trades());
        assert_eq!(account.completed_trades(), before.completed_trades());
    }
}
