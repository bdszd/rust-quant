use std::{
    collections::BTreeSet,
    env,
    error::Error,
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    process::Stdio,
};

use rust_decimal::{Decimal, prelude::ToPrimitive};
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use sqlx::{PgPool, Row, postgres::PgPoolOptions};
use tokio::{
    io::{AsyncBufReadExt, BufReader},
    process::Command,
};
use uuid::Uuid;

const DATASET_ID: &str = "00000000-0000-0000-0000-000000000003";
const DATASET_NAME: &str = "A股日线行情（a-share-raw-v0）";
const SOURCE_TYPE: &str = "a_share_data";
const IMPORTER_VERSION: &str = "a-share-archive-v1";
const BATCH_SIZE: usize = 5_000;

const COPY_RAW_SQL: &str = r#"
COPY market_raw_daily_bars
    (dataset_id, source_type, source_symbol, source_date, raw_payload,
     batch_key, source_file, quality_issues)
FROM STDIN WITH (FORMAT CSV, NULL '\N')
"#;

const COPY_BARS_SQL: &str = r#"
COPY market_daily_bars
    (dataset_id, symbol, trade_date, open, high, low, close, volume, amount)
FROM STDIN WITH (FORMAT CSV, NULL '\N')
"#;

#[derive(Debug, Deserialize)]
struct StreamItem {
    source_file: String,
    record: Option<RawRecord>,
}

#[derive(Debug, Deserialize, serde::Serialize)]
struct RawRecord {
    date: Option<String>,
    code: Option<String>,
    open: Option<String>,
    high: Option<String>,
    low: Option<String>,
    close: Option<String>,
    preclose: Option<String>,
    volume: Option<String>,
    amount: Option<String>,
    adjustflag: Option<String>,
    turn: Option<String>,
    tradestatus: Option<String>,
    #[serde(rename = "pctChg")]
    pct_chg: Option<String>,
    #[serde(rename = "isST")]
    is_st: Option<String>,
}

#[derive(Debug)]
struct RawCopyRow {
    source_symbol: String,
    source_date: String,
    payload: Value,
    source_file: String,
    quality_issues: Vec<String>,
}

#[derive(Debug)]
struct BarRow {
    symbol: String,
    trade_date: String,
    open: Decimal,
    high: Decimal,
    low: Decimal,
    close: Decimal,
    volume: i64,
    amount: Option<Decimal>,
}

#[derive(Default)]
struct ImportStats {
    raw_rows: i64,
    standard_rows: i64,
    rejected_rows: i64,
    source_files: BTreeSet<String>,
    first_trade_date: Option<String>,
    last_trade_date: Option<String>,
    bars_sha256: String,
}

#[tokio::main]
async fn main() {
    if let Err(error) = run().await {
        eprintln!("导入失败：{error}");
        std::process::exit(1);
    }
}

async fn run() -> Result<(), Box<dyn Error>> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let archive = env::var_os("A_SHARE_ARCHIVE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from("/media/sf_sharing/rust-quant-data/raw/a-share-raw-v0.tar")
        });
    let helper = root.join("apps/backend/scripts/stream_a_share_archive.py");
    if !archive.is_file() {
        return Err(format!("找不到 A 股数据归档：{}", archive.display()).into());
    }
    if !helper.is_file() {
        return Err(format!("找不到 Parquet 读取脚本：{}", helper.display()).into());
    }

    let raw_sha256 = sha256_file(&archive)?;
    let batch_key = format!("a-share-raw-v0-{}-v1", &raw_sha256[..16]);
    println!("数据归档：{}", archive.display());
    println!("归档 SHA256：{raw_sha256}");
    println!("导入批次：{batch_key}");
    println!("每批最多处理 {BATCH_SIZE} 条 Raw 记录。");

    let database_url =
        env::var("DATABASE_URL").map_err(|_| "导入前必须设置 DATABASE_URL")?;
    let pool = PgPoolOptions::new()
        .max_connections(2)
        .connect(&database_url)
        .await?;

    let dataset_id = Uuid::parse_str(DATASET_ID)?;
    match prepare_import(&pool, dataset_id, &batch_key, &raw_sha256).await? {
        PrepareResult::AlreadyCompleted => {
            println!("该归档快照已经成功导入，本次不重复写入。");
            pool.close().await;
            return Ok(());
        }
        PrepareResult::Started => {}
    }

    let import_result = stream_and_import(
        &pool,
        &root,
        &helper,
        &archive,
        dataset_id,
        &batch_key,
    )
    .await;

    match import_result {
        Ok(stats) => {
            if stats.raw_rows == 0 || stats.standard_rows == 0 {
                mark_failed(&pool, &batch_key).await?;
                return Err("归档中没有可导入的 Raw 行情或标准行情为空".into());
            }
            if let Err(error) = complete_import(&pool, dataset_id, &batch_key, &raw_sha256, &stats).await {
                if let Err(mark_error) = mark_failed(&pool, &batch_key).await {
                    eprintln!("同时更新批次失败状态时出错：{mark_error}");
                }
                return Err(error);
            }
            println!("导入成功：");
            println!("  Raw 行数：{}", stats.raw_rows);
            println!("  标准行情行数：{}", stats.standard_rows);
            println!("  未标准化交易记录：{}", stats.rejected_rows);
            println!("  Parquet 文件数：{}", stats.source_files.len());
            println!(
                "  日期范围：{} 至 {}",
                stats.first_trade_date.as_deref().unwrap_or("-"),
                stats.last_trade_date.as_deref().unwrap_or("-")
            );
            println!("  Raw SHA256：{raw_sha256}");
            println!("  Bars SHA256：{}", stats.bars_sha256);
            println!("  数据集 ID：{DATASET_ID}");
        }
        Err(error) => {
            if let Err(mark_error) = mark_failed(&pool, &batch_key).await {
                eprintln!("同时更新批次失败状态时出错：{mark_error}");
            }
            return Err(error);
        }
    }

    pool.close().await;
    Ok(())
}

enum PrepareResult {
    Started,
    AlreadyCompleted,
}

async fn prepare_import(
    pool: &PgPool,
    dataset_id: Uuid,
    batch_key: &str,
    raw_sha256: &str,
) -> Result<PrepareResult, Box<dyn Error>> {
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext($1))")
        .bind(batch_key)
        .execute(&mut *tx)
        .await?;

    let existing = sqlx::query(
        "SELECT raw_sha256, status FROM market_data_import_batches WHERE batch_key = $1",
    )
    .bind(batch_key)
    .fetch_optional(&mut *tx)
    .await?;

    if let Some(row) = existing {
        let existing_hash: String = row.try_get("raw_sha256")?;
        let status: String = row.try_get("status")?;
        tx.rollback().await?;
        if existing_hash != raw_sha256 {
            return Err("批次键对应的归档指纹不一致；已停止导入".into());
        }
        if status == "completed" {
            return Ok(PrepareResult::AlreadyCompleted);
        }
        return Err(format!(
            "该批次当前状态为 {status}，不会自动覆盖或清理部分导入的数据。请先检查数据库中的批次和数据集。"
        )
        .into());
    }

    let dataset_exists: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM market_datasets WHERE id = $1)")
            .bind(dataset_id)
            .fetch_one(&mut *tx)
            .await?;
    if dataset_exists {
        tx.rollback().await?;
        return Err(
            "目标数据集 ID 已存在但没有对应批次记录。为避免混入旧数据，已中止；请先人工检查数据库。"
                .into(),
        );
    }

    sqlx::query(
        r#"INSERT INTO market_datasets
           (id, name, owner_type, owner_user_id, source_type, status)
           VALUES ($1, $2, 'platform', NULL, $3, 'archived')"#,
    )
    .bind(dataset_id)
    .bind(DATASET_NAME)
    .bind(SOURCE_TYPE)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        r#"INSERT INTO market_data_import_batches
           (batch_key, dataset_id, raw_sha256, bars_sha256, raw_rows,
            standard_rows, source_file_count, rejected_rows, status, importer_version)
           VALUES ($1, $2, $3, NULL, 0, 0, 0, 0, 'running', $4)"#,
    )
    .bind(batch_key)
    .bind(dataset_id)
    .bind(raw_sha256)
    .bind(IMPORTER_VERSION)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(PrepareResult::Started)
}

async fn stream_and_import(
    pool: &PgPool,
    root: &Path,
    helper: &Path,
    archive: &Path,
    dataset_id: Uuid,
    batch_key: &str,
) -> Result<ImportStats, Box<dyn Error>> {
    let python = env::var("PYTHON").unwrap_or_else(|_| "python3".to_string());
    let mut child = Command::new(python)
        .arg(helper)
        .arg("--archive")
        .arg(archive)
        .current_dir(root)
        .env("PYTHONUNBUFFERED", "1")
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .kill_on_drop(true)
        .spawn()?;

    let stdout = child.stdout.take().ok_or("无法读取 Python 读取器的标准输出")?;
    let mut reader = BufReader::new(stdout);
    let mut stats = ImportStats::default();
    let mut raw_chunk = Vec::with_capacity(BATCH_SIZE);
    let mut bars_chunk = Vec::with_capacity(BATCH_SIZE);
    let mut bars_hasher = Sha256::new();
    let mut line = String::new();

    loop {
        line.clear();
        let bytes = reader.read_line(&mut line).await?;
        if bytes == 0 {
            break;
        }
        if line.trim().is_empty() {
            continue;
        }

        let item: StreamItem = serde_json::from_str(&line)?;
        stats.source_files.insert(item.source_file.clone());

        let source_file = item.source_file;
        let Some(record) = item.record else {
            continue;
        };
        let (raw_row, bar, rejected) = normalize_item(source_file, record)?;
        raw_chunk.push(raw_row);
        if let Some(bar) = bar {
            update_bars_hash(&mut bars_hasher, &bar);
            update_date_range(&mut stats, &bar.trade_date);
            bars_chunk.push(bar);
            stats.standard_rows += 1;
        } else if rejected {
            stats.rejected_rows += 1;
        }
        stats.raw_rows += 1;

        if raw_chunk.len() >= BATCH_SIZE {
            flush_chunk(
                pool,
                dataset_id,
                batch_key,
                &mut raw_chunk,
                &mut bars_chunk,
                &stats,
            )
            .await?;
            println!(
                "已处理 Raw {} 条，标准行情 {} 条",
                stats.raw_rows, stats.standard_rows
            );
        }
    }

    let status = child.wait().await?;
    if !status.success() {
        return Err(format!("Python Parquet 读取器异常退出：{status}").into());
    }

    if !raw_chunk.is_empty() {
        flush_chunk(
            pool,
            dataset_id,
            batch_key,
            &mut raw_chunk,
            &mut bars_chunk,
            &stats,
        )
        .await?;
    }

    stats.bars_sha256 = format!("{:x}", bars_hasher.finalize());
    Ok(stats)
}

fn normalize_item(
    item: StreamItem,
) -> Result<(RawCopyRow, Option<BarRow>, bool), Box<dyn Error>> {
    let record = item.record;
    let source_symbol = record.code.clone().unwrap_or_default();
    let source_date = record.date.clone().unwrap_or_default();
    let payload = serde_json::to_value(&record)?;
    let mut issues = Vec::new();

    let normalized_date = normalize_date(&source_date);
    if normalized_date.is_none() {
        issues.push("invalid_trade_date".to_string());
    }

    let normalized_symbol = normalize_symbol(&source_symbol, &source_file);
    if normalized_symbol.is_none() {
        issues.push("invalid_symbol".to_string());
    }

    let trade_status = record.tradestatus.as_deref().unwrap_or("").trim();
    if trade_status == "0" {
        issues.push("suspended".to_string());
    } else if trade_status != "1" {
        issues.push("invalid_trade_status".to_string());
    }

    let mut bar = None;
    let mut rejected = false;
    if trade_status == "1" {
        let parsed_ohlc = parse_ohlc(&record);
        let parsed_volume = parse_volume(record.volume.as_deref());
        match (
            normalized_date.as_ref(),
            normalized_symbol.as_ref(),
            parsed_ohlc,
            parsed_volume,
        ) {
            (Some(date), Some(symbol), Some((open, high, low, close)), Some(volume)) => {
                let amount = parse_optional_nonnegative(record.amount.as_deref());
                if record.amount.as_deref().is_some_and(|v| !v.trim().is_empty())
                    && amount.is_none()
                {
                    issues.push("invalid_amount".to_string());
                }
                bar = Some(BarRow {
                    symbol: symbol.clone(),
                    trade_date: date.clone(),
                    open,
                    high,
                    low,
                    close,
                    volume,
                    amount,
                });
            }
            _ => {
                rejected = true;
                if parsed_ohlc.is_none() {
                    issues.push("invalid_or_missing_ohlc".to_string());
                }
                if parsed_volume.is_none() {
                    issues.push("invalid_or_missing_volume".to_string());
                }
            }
        }
    }

    Ok((
        RawCopyRow {
            source_symbol,
            source_date,
            payload,
            source_file,
            quality_issues: issues,
        },
        bar,
        rejected,
    ))
}

fn parse_ohlc(record: &RawRecord) -> Option<(Decimal, Decimal, Decimal, Decimal)> {
    let open = parse_decimal(record.open.as_deref())?;
    let high = parse_decimal(record.high.as_deref())?;
    let low = parse_decimal(record.low.as_deref())?;
    let close = parse_decimal(record.close.as_deref())?;
    if open <= Decimal::ZERO
        || high <= Decimal::ZERO
        || low <= Decimal::ZERO
        || close <= Decimal::ZERO
        || high < low
        || high < open
        || high < close
        || low > open
        || low > close
    {
        return None;
    }
    Some((open, high, low, close))
}

fn parse_volume(value: Option<&str>) -> Option<i64> {
    let decimal = parse_decimal(value)?;
    if decimal < Decimal::ZERO || !decimal.fract().is_zero() {
        return None;
    }
    decimal.to_i64()
}

fn parse_optional_nonnegative(value: Option<&str>) -> Option<Decimal> {
    let value = value?.trim();
    if value.is_empty() {
        return None;
    }
    let decimal = Decimal::from_str_exact(value).ok()?;
    (decimal >= Decimal::ZERO).then_some(decimal)
}

fn parse_decimal(value: Option<&str>) -> Option<Decimal> {
    Decimal::from_str_exact(value?.trim()).ok()
}

fn normalize_date(value: &str) -> Option<String> {
    let value = value.trim();
    let normalized = if value.len() == 8 && value.bytes().all(|b| b.is_ascii_digit()) {
        format!("{}-{}-{}", &value[0..4], &value[4..6], &value[6..8])
    } else if value.len() == 10
        && value.as_bytes().get(4) == Some(&b'-')
        && value.as_bytes().get(7) == Some(&b'-')
    {
        value.to_string()
    } else {
        return None;
    };
    let bytes = normalized.as_bytes();
    if !bytes.iter().enumerate().all(|(index, byte)| {
        if index == 4 || index == 7 {
            *byte == b'-'
        } else {
            byte.is_ascii_digit()
        }
    }) {
        return None;
    }
    Some(normalized)
}

fn normalize_symbol(code: &str, source_file: &str) -> Option<String> {
    let code = code.trim().to_ascii_lowercase();
    let (digits, suffix) = if let Some(digits) = code.strip_prefix("sh.") {
        (digits, "SH")
    } else if let Some(digits) = code.strip_prefix("sz.") {
        (digits, "SZ")
    } else {
        let file = Path::new(source_file).file_stem()?.to_str()?;
        let file = file.strip_prefix("CN_")?;
        let (exchange, digits) = file.split_once('_')?;
        let suffix = match exchange {
            "SSE" => "SH",
            "SZSE" => "SZ",
            _ => return None,
        };
        (digits, suffix)
    };
    if digits.len() != 6 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some(format!("{digits}.{suffix}"))
}

fn update_bars_hash(hasher: &mut Sha256, bar: &BarRow) {
    let amount = bar.amount.map(|value| value.normalize().to_string()).unwrap_or_default();
    let line = format!(
        "{}|{}|{}|{}|{}|{}|{}|{}\n",
        bar.symbol,
        bar.trade_date,
        bar.open.normalize(),
        bar.high.normalize(),
        bar.low.normalize(),
        bar.close.normalize(),
        bar.volume,
        amount
    );
    hasher.update(line.as_bytes());
}

fn update_date_range(stats: &mut ImportStats, date: &str) {
    if stats.first_trade_date.as_deref().is_none_or(|current| date < current) {
        stats.first_trade_date = Some(date.to_string());
    }
    if stats.last_trade_date.as_deref().is_none_or(|current| date > current) {
        stats.last_trade_date = Some(date.to_string());
    }
}

async fn flush_chunk(
    pool: &PgPool,
    dataset_id: Uuid,
    batch_key: &str,
    raw_rows: &mut Vec<RawCopyRow>,
    bars: &mut Vec<BarRow>,
    stats: &ImportStats,
) -> Result<(), Box<dyn Error>> {
    let raw_csv = encode_raw_csv(dataset_id, batch_key, raw_rows)?;
    let bars_csv = encode_bars_csv(dataset_id, bars)?;
    let symbols: Vec<String> = bars
        .iter()
        .map(|bar| bar.symbol.clone())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();

    let mut tx = pool.begin().await?;
    {
        let mut copy = (&mut *tx).copy_in_raw(COPY_RAW_SQL).await?;
        copy.send(raw_csv.as_slice()).await?;
        copy.finish().await?;
    }

    if !symbols.is_empty() {
        sqlx::query(
            "INSERT INTO market_symbols(symbol) SELECT unnest($1::text[]) ON CONFLICT (symbol) DO NOTHING",
        )
        .bind(&symbols)
        .execute(&mut *tx)
        .await?;
    }

    if !bars_csv.is_empty() {
        let mut copy = (&mut *tx).copy_in_raw(COPY_BARS_SQL).await?;
        copy.send(bars_csv.as_slice()).await?;
        copy.finish().await?;
    }

    sqlx::query(
        r#"UPDATE market_data_import_batches
           SET raw_rows = $2, standard_rows = $3, rejected_rows = $4,
               source_file_count = $5
           WHERE batch_key = $1 AND status = 'running'"#,
    )
    .bind(batch_key)
    .bind(stats.raw_rows)
    .bind(stats.standard_rows)
    .bind(stats.rejected_rows)
    .bind(stats.source_files.len() as i32)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    raw_rows.clear();
    bars.clear();
    Ok(())
}

fn encode_raw_csv(
    dataset_id: Uuid,
    batch_key: &str,
    rows: &[RawCopyRow],
) -> Result<Vec<u8>, Box<dyn Error>> {
    let mut writer = csv::WriterBuilder::new()
        .has_headers(false)
        .from_writer(Vec::new());
    let dataset = dataset_id.to_string();
    for row in rows {
        let payload = serde_json::to_string(&row.payload)?;
        let issues = serde_json::to_string(&row.quality_issues)?;
        writer.write_record([
            dataset.as_str(),
            SOURCE_TYPE,
            row.source_symbol.as_str(),
            row.source_date.as_str(),
            payload.as_str(),
            batch_key,
            row.source_file.as_str(),
            issues.as_str(),
        ])?;
    }
    Ok(writer.into_inner()?)
}

fn encode_bars_csv(dataset_id: Uuid, bars: &[BarRow]) -> Result<Vec<u8>, Box<dyn Error>> {
    let mut writer = csv::WriterBuilder::new()
        .has_headers(false)
        .from_writer(Vec::new());
    let dataset = dataset_id.to_string();
    for bar in bars {
        let open = bar.open.normalize().to_string();
        let high = bar.high.normalize().to_string();
        let low = bar.low.normalize().to_string();
        let close = bar.close.normalize().to_string();
        let volume = bar.volume.to_string();
        let amount = bar
            .amount
            .map(|value| value.normalize().to_string())
            .unwrap_or_else(|| "\\N".to_string());
        writer.write_record([
            dataset.as_str(),
            bar.symbol.as_str(),
            bar.trade_date.as_str(),
            open.as_str(),
            high.as_str(),
            low.as_str(),
            close.as_str(),
            volume.as_str(),
            amount.as_str(),
        ])?;
    }
    Ok(writer.into_inner()?)
}

fn sha256_file(path: &Path) -> Result<String, Box<dyn Error>> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = [0_u8; 1024 * 1024];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

async fn complete_import(
    pool: &PgPool,
    dataset_id: Uuid,
    batch_key: &str,
    raw_sha256: &str,
    stats: &ImportStats,
) -> Result<(), Box<dyn Error>> {
    let first_date = stats.first_trade_date.as_deref().ok_or("没有标准行情日期")?;
    let last_date = stats.last_trade_date.as_deref().ok_or("没有标准行情日期")?;

    let mut tx = pool.begin().await?;
    sqlx::query(
        r#"UPDATE market_data_import_batches
           SET raw_sha256 = $2, bars_sha256 = $3, raw_rows = $4,
               standard_rows = $5, rejected_rows = $6, source_file_count = $7,
               first_trade_date = $8::date, last_trade_date = $9::date,
               imported_at = NOW(), completed_at = NOW(), status = 'completed'
           WHERE batch_key = $1 AND status = 'running'"#,
    )
    .bind(batch_key)
    .bind(raw_sha256)
    .bind(&stats.bars_sha256)
    .bind(stats.raw_rows)
    .bind(stats.standard_rows)
    .bind(stats.rejected_rows)
    .bind(stats.source_files.len() as i32)
    .bind(first_date)
    .bind(last_date)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        "UPDATE market_datasets SET status = 'active', updated_at = NOW() WHERE id = $1 AND status = 'archived'",
    )
    .bind(dataset_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

async fn mark_failed(pool: &PgPool, batch_key: &str) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE market_data_import_batches SET status = 'failed', completed_at = NOW() WHERE batch_key = $1 AND status = 'running'",
    )
    .bind(batch_key)
    .execute(pool)
    .await?;
    Ok(())
}
