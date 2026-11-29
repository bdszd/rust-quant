#!/usr/bin/env python3
"""Stream daily-bar rows from the A-share TAR archive as newline-delimited JSON.

Only raw/bars_daily/*.parquet members are read. Each member is extracted to a
temporary file and removed before the next member is processed; the archive is
never unpacked as a whole. JSON records are written to stdout, diagnostics to
stderr so the Rust importer can consume stdout safely.
"""

from __future__ import annotations

import argparse
import json
import shutil
import sys
import tarfile
import tempfile
from pathlib import PurePosixPath

import duckdb

EXPECTED_COLUMNS = (
    "date",
    "code",
    "open",
    "high",
    "low",
    "close",
    "preclose",
    "volume",
    "amount",
    "adjustflag",
    "turn",
    "tradestatus",
    "pctChg",
    "isST",
)


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser()
    parser.add_argument("--archive", required=True)
    parser.add_argument("--chunk-size", type=int, default=1000)
    parser.add_argument("--limit-files", type=int, default=0,
                        help="test only the first N parquet files; 0 means all")
    return parser.parse_args()


def parquet_members(archive: tarfile.TarFile):
    for member in archive:
        name = member.name
        path = PurePosixPath(name)
        if (
            member.isfile()
            and name.startswith("raw/bars_daily/")
            and name.endswith(".parquet")
            and not path.name.startswith("._")
        ):
            yield member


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

                temp_path = PurePosixPath(temp_dir) / f"{file_count:06d}.parquet"
                with source, open(temp_path, "wb") as target:
                    shutil.copyfileobj(source, target, length=1024 * 1024)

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
                                column: (None if value is None else str(value))
                                for column, value in zip(columns, values, strict=True)
                            }
                            output = {
                                "source_file": member.name,
                                "record": record,
                            }
                            sys.stdout.write(
                                json.dumps(output, ensure_ascii=False, separators=(",", ":"))
                                + "\\n"
                            )
                            row_count += 1
                    sys.stdout.flush()
                finally:
                    connection.close()

                file_count += 1
                print(
                    f"读取文件 {file_count}: {member.name}；累计记录 {row_count}",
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
