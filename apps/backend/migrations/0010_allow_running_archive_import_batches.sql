-- 0010: Allow an archive import batch to be created before streaming finishes.
--
-- The source archive hash is available before import starts. The normalized
-- bars hash and observed date range are only known after processing all rows.
ALTER TABLE market_data_import_batches
    ALTER COLUMN bars_sha256 DROP NOT NULL,
    ALTER COLUMN first_trade_date DROP NOT NULL,
    ALTER COLUMN last_trade_date DROP NOT NULL;

-- A batch may be marked completed only after its final fingerprint and
-- observed date range have been recorded.
ALTER TABLE market_data_import_batches
    ADD CONSTRAINT chk_market_data_import_batches_completed_metadata
    CHECK (
        status <> 'completed'
        OR (
            bars_sha256 IS NOT NULL
            AND first_trade_date IS NOT NULL
            AND last_trade_date IS NOT NULL
            AND completed_at IS NOT NULL
            AND first_trade_date <= last_trade_date
        )
    );
