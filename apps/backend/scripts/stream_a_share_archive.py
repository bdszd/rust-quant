#!/usr/bin/env python3
"""Stream A-share daily-bar Parquet rows from a TAR archive as JSONL."""

from __future__ import annotations

import argparse
import json
import shutil
import sys
import tarfile
import tempfile
from pathlib import Path, PurePosixPath

import duckdb

EXPECTED_COLUMNS = (
    "date", "code", "open", "high", "low", "close", "preclose",
    "volume", "amount", "adjustflag", "turn", "tradestatus", "pctChg", "isST",
)


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser()
    parser.add_argument("--archive", required=True)
    parser.add_argument("--chunk-size", type=int, default=1000)
    parser.add_argument(
        "--limit-files", type=int, default=0,
        help="test only the first N parquet files; 0 means all",
    )
    return parser.parse_args()


def parquet_members(archive: tarfile.TarFile):
    for member in archive:
        path = PurePosixPath(member.name)
        if (
            member.isfile()
            and member.name.startswith("raw/bars_daily/")
            and member.name.endswith(".parquet")
            and not path.name.startswith("._")
        ):
            yield member


def emit_file_marker(name: str) -> None:
    """Keep empty Parquet files in the import-batch source-file count."""
    sys.stdout.write(
        json.dumps({"source_file": name, "record": None}, separators=(",", ":")) + "\n"
    )
    sys.stdout.flush()


def main() -> int:
    args = parse_args()
    if args.chunk_size < 1:
        raise SystemExit("--chunk-size must be positive")

    file_count = 0
    row_count = 0
    with tarfile.open(args.archive, mode="r:*") as archive:
        with tempfile.TemporaryDirectory(prefix="rust-quant-parquet-") as temp_dir:
            for member in parquet_members(archive):
                if args.limit_files and file_count >= args.limit_files:
                    break

                source = archive.extractfile(member)
                if source is None:
                    raise RuntimeError(f"cannot read archive member: {member.name}")

                temp_path = Path(temp_dir) / f"{file_count:06d}.parquet"
                with source, temp_path.open("wb") as target:
                    shutil.copyfileobj(source, target, length=1024 * 1024)

                file_rows = 0
                connection = duckdb.connect(database=":memory:")
                try:
                    reader = connection.execute(
                        "SELECT * FROM read_parquet(?)", [str(temp_path)]
                    )
                    columns = tuple(item[0] for item in reader.description)
                    if columns != EXPECTED_COLUMNS:
                        raise RuntimeError(
                            f"{member.name}: unexpected columns {columns!r}"
                        )

                    while True:
                        rows = reader.fetchmany(args.chunk_size)
                        if not rows:
                            break
                        for values in rows:
                            record = {
                                column: None if value is None else str(value)
                                for column, value in zip(columns, values, strict=True)
                            }
                            output = {
                                "source_file": member.name,
                                "record": record,
                            }
                            sys.stdout.write(
                                json.dumps(output, ensure_ascii=False, separators=(",", ":"))
                                + "\n"
                            )
                            file_rows += 1
                            row_count += 1
                    sys.stdout.flush()
                finally:
                    connection.close()
                    temp_path.unlink(missing_ok=True)

                if file_rows == 0:
                    emit_file_marker(member.name)

                file_count += 1
                print(
                    f"读取文件 {file_count}: {member.name}；"
                    f"本文件 {file_rows} 条；累计 {row_count} 条",
                    file=sys.stderr,
                    flush=True,
                )

    print(
        f"读取结束：文件 {file_count} 个，记录 {row_count} 条",
        file=sys.stderr,
        flush=True,
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
