-- 0009: Extend raw market-data provenance and import-batch tracking.
--
-- Existing rows remain readable. Their source_file and batch_key are NULL
-- because the original importer did not retain per-file provenance.

ALTER TABLE market_raw_daily_bars
    RENAME COLUMN symbol TO source_symbol;

ALTER TABLE market_raw_daily_bars
    RENAME COLUMN trade_date TO source_date;

ALTER TABLE market_raw_daily_bars
    ADD COLUMN batch_key TEXT,
    ADD COLUMN source_file TEXT,
    ADD COLUMN quality_issues JSONB NOT NULL DEFAULT '[]'::jsonb;

ALTER TABLE market_raw_daily_bars
    ADD CONSTRAINT chk_market_raw_daily_bars_quality_issues_array
        CHECK (jsonb_typeof(quality_issues) = 'array');

ALTER TABLE market_raw_daily_bars
    DROP CONSTRAINT chk_market_raw_daily_bars_source;

ALTER TABLE market_raw_daily_bars
    ADD CONSTRAINT chk_market_raw_daily_bars_source
        CHECK (source_type IN ('tushare', 'csv', 'legacy', 'a_share_data'));

-- A composite key prevents a raw row from claiming a batch belonging to
-- another dataset. batch_key remains globally unique as the primary key.
ALTER TABLE market_data_import_batches
    ADD CONSTRAINT uq_market_data_import_batches_key_dataset
        UNIQUE (batch_key, dataset_id);

ALTER TABLE market_raw_daily_bars
    ADD CONSTRAINT fk_market_raw_daily_bars_batch_dataset
        FOREIGN KEY (batch_key, dataset_id)
        REFERENCES market_data_import_batches (batch_key, dataset_id)
        ON DELETE CASCADE;

-- Preserve the original hash/row-count columns for existing imports.
-- For the archive importer, raw_sha256 identifies the source archive and
-- bars_sha256 identifies the deterministic normalized output snapshot.
ALTER TABLE market_data_import_batches
    ADD COLUMN source_file_count INTEGER NOT NULL DEFAULT 0
        CHECK (source_file_count >= 0),
    ADD COLUMN rejected_rows BIGINT NOT NULL DEFAULT 0
        CHECK (rejected_rows >= 0),
    ADD COLUMN status VARCHAR(20) NOT NULL DEFAULT 'completed',
    ADD COLUMN importer_version VARCHAR(40),
    ADD COLUMN started_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    ADD COLUMN completed_at TIMESTAMPTZ;

ALTER TABLE market_data_import_batches
    ADD CONSTRAINT chk_market_data_import_batches_status
        CHECK (status IN ('running', 'completed', 'failed'));

-- Existing completed imports have already finished.
UPDATE market_data_import_batches
SET completed_at = imported_at
WHERE status = 'completed'
  AND completed_at IS NULL;

CREATE INDEX IF NOT EXISTS idx_market_raw_daily_bars_batch
    ON market_raw_daily_bars (batch_key, id);

CREATE INDEX IF NOT EXISTS idx_market_raw_daily_bars_dataset_date
    ON market_raw_daily_bars (dataset_id, source_date);
