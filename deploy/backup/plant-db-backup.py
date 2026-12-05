#!/usr/bin/env python3
"""Copies the plant database and keeps the newest copies.

Usage: plant-db-backup.py <database> <backup dir> <copies to keep>

Uses SQLite's backup API, which gives a consistent copy even while the app is
writing to the database. Each copy is checked before it replaces the day's
earlier copy, if any.
"""

import datetime
import pathlib
import sqlite3
import sys


def main() -> int:
    if len(sys.argv) != 4:
        print(__doc__, file=sys.stderr)
        return 2
    source_path = pathlib.Path(sys.argv[1])
    backup_dir = pathlib.Path(sys.argv[2])
    keep = int(sys.argv[3])
    if keep < 1:
        print("keep at least one copy", file=sys.stderr)
        return 2

    backup_dir.mkdir(parents=True, exist_ok=True)
    stamp = datetime.date.today().isoformat()
    final = backup_dir / f"data-{stamp}.db"
    tmp = backup_dir / f".data-{stamp}.db.tmp"
    tmp.unlink(missing_ok=True)

    # Waits up to 30 s if the app holds a write lock.
    source = sqlite3.connect(f"file:{source_path}?mode=ro", uri=True, timeout=30)
    target = sqlite3.connect(tmp)
    try:
        source.backup(target)
        result = target.execute("PRAGMA integrity_check").fetchone()[0]
    finally:
        target.close()
        source.close()
    if result != "ok":
        tmp.unlink(missing_ok=True)
        print(f"integrity check failed: {result}", file=sys.stderr)
        return 1
    tmp.replace(final)

    # Names sort by date, so everything but the newest `keep` copies goes.
    copies = sorted(backup_dir.glob("data-*.db"))
    for old in copies[:-keep]:
        old.unlink()

    size_kb = final.stat().st_size // 1024
    print(f"copied {source_path} to {final} ({size_kb} KiB), keeping {min(len(copies), keep)} copies")
    return 0


if __name__ == "__main__":
    sys.exit(main())
