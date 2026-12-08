use serde::{Deserialize, Serialize};

use crate::order::Side;

/// 一笔已经完成的成交。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Fill {
    pub order_id: u64,
    pub date: String,
    pub symbol: String,
    pub side: Side,
    pub quantity: u64,
    pub price: f64,
    pub fee: f64,
}

impl Fill {
    pub fn validate(&self) -> Result<(), String> {
        if self.symbol.trim().is_empty() {
            return Err("symbol 不能为空".into());
        }

        validate_date(&self.date)?;

        if self.quantity == 0 {
            return Err("成交数量必须大于 0".into());
        }

        if !self.price.is_finite() || self.price <= 0.0 {
            return Err("成交价格必须是有限的正数".into());
        }

        if !self.fee.is_finite() || self.fee < 0.0 {
            return Err("手续费必须是有限的非负数".into());
        }

        Ok(())
    }
}

/// 校验严格的 YYYY-MM-DD 日期，避免非标准字符串破坏日期排序语义。
pub(crate) fn validate_date(date: &str) -> Result<(), String> {
    let bytes = date.as_bytes();
    if bytes.len() != 10
        || bytes[4] != b'-'
        || bytes[7] != b'-'
        || !bytes[..4].iter().all(u8::is_ascii_digit)
        || !bytes[5..7].iter().all(u8::is_ascii_digit)
        || !bytes[8..10].iter().all(u8::is_ascii_digit)
    {
        return Err("日期必须采用 YYYY-MM-DD 格式".into());
    }

    let year = date[0..4].parse::<u32>().map_err(|_| "年份无效")?;
    let month = date[5..7].parse::<u32>().map_err(|_| "月份无效")?;
    let day = date[8..10].parse::<u32>().map_err(|_| "日期无效")?;

    let days_in_month = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if year % 400 == 0 || (year % 4 == 0 && year % 100 != 0) => 29,
        2 => 28,
        _ => return Err("月份必须在 01 到 12 之间".into()),
    };

    if day == 0 || day > days_in_month {
        return Err("日期超出该月份的有效范围".into());
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_invalid_fill_price() {
        let fill = Fill {
            order_id: 1,
            date: "2025-01-01".into(),
            symbol: "000001.SZ".into(),
            side: Side::Buy,
            quantity: 10,
            price: f64::NAN,
            fee: 1.0,
        };

        assert!(fill.validate().is_err());
    }

    #[test]
    fn rejects_invalid_calendar_dates() {
        for date in ["2025-02-29", "2025-13-01", "2025-04-31", "20250101"] {
            let fill = Fill {
                order_id: 1,
                date: date.into(),
                symbol: "AAA".into(),
                side: Side::Buy,
                quantity: 1,
                price: 1.0,
                fee: 0.0,
            };

            assert!(fill.validate().is_err(), "date should be rejected: {date}");
        }
    }

    #[test]
    fn accepts_leap_day() {
        let fill = Fill {
            order_id: 1,
            date: "2024-02-29".into(),
            symbol: "AAA".into(),
            side: Side::Buy,
            quantity: 1,
            price: 1.0,
            fee: 0.0,
        };

        assert!(fill.validate().is_ok());
    }
}
