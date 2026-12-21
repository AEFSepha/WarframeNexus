"""Build a clean, reproducible payload. Never copy a user's database wholesale."""
import argparse
import json
from pathlib import Path
import shutil
import sqlite3
import tomllib

ROOT = Path(__file__).resolve().parents[1]

def prepare(source, runtime, output):
    output.mkdir(parents=True, exist_ok=True)
    exe = ROOT / "target/release/nexus-desktop.exe"
    if not exe.is_file():
        raise SystemExit("Build the release application first")
    shutil.copy2(exe, output / exe.name)
    shutil.copy2(runtime / "vcruntime140.dll", output / "vcruntime140.dll")
    for name in ["LICENSE"]:
        shutil.copy2(ROOT / name, output / name)
    shutil.copytree(ROOT / "licenses", output / "licenses", dirs_exist_ok=True)
    (output / "licenses/VC-RUNTIME-NOTICE.txt").write_text(
        "Microsoft Visual C++ Runtime. Copyright Microsoft Corporation.\n"
        "Redistributed from the Visual Studio Build Tools VC143 x64 Redistributable.\n"
        "https://learn.microsoft.com/cpp/windows/redistributing-visual-cpp-files\n", encoding="utf-8")
    (output / "README.txt").write_text(
        "WARFRAME NEXUS — Windows x64 preview\n\n"
        "Start Nexus using its Start menu or desktop shortcut.\n"
        "The encyclopedia catalog is included. Images, live prices and world state require Internet on first use.\n"
        "Your database and images are in the data folder beside the application.\n"
        "Updates and uninstall preserve that folder. Remove it manually only if you want to erase your data.\n"
        "Launch errors: data/startup.log; fallback: %TEMP%/WarframeNexus/startup.log.\n\n"
        "Independent community application. Warframe belongs to Digital Extremes.\n"
        "Source licenses are in the licenses folder.\n", encoding="utf-8")
    seed = output / "catalog.sqlite3"
    if seed.exists():
        seed.unlink()
    db = sqlite3.connect(seed)
    # Build only the repository schema, with empty personal tables/default settings.
    for migration in sorted((ROOT / "migrations").glob("*.sql")):
        db.executescript(migration.read_text(encoding="utf-8-sig"))
    src = sqlite3.connect(source.as_uri() + "?mode=ro", uri=True)
    schema = src.execute("select sql from sqlite_master where name='_sqlx_migrations'").fetchone()[0]
    db.execute(schema)
    migrations = src.execute("select * from _sqlx_migrations where success=1").fetchall()
    expected = len(list((ROOT / "migrations").glob("*.sql")))
    assert len(migrations) == expected, "Source catalog schema is out of date"
    db.executemany("insert into _sqlx_migrations values (?,?,?,?,?,?)", migrations)
    items = src.execute("select * from items where active=1").fetchall()
    assert items, "Cannot distribute an empty seed catalog"
    db.executemany("insert into items values (?,?,?,?,?,?,?,?,?)", items)
    latest = src.execute("select fetched_at,item_count,source from sync_history order by fetched_at desc limit 1").fetchone()
    if latest:
        db.execute("insert into sync_history(fetched_at,item_count,source) values (?,?,?)", latest)
    src.close()
    db.commit()
    db.execute("vacuum")
    assert db.execute("pragma quick_check").fetchone()[0] == "ok"
    assert not db.execute("pragma foreign_key_check").fetchall()
    private = ["user_items", "inventory", "goals", "mastery_records", "foundry_jobs", "local_builds", "library_favorites", "library_recent", "http_cache", "market_items", "market_links"]
    for table in private:
        assert db.execute(f"select count(*) from {table}").fetchone()[0] == 0, table
    assert db.execute("select count(*) from item_search").fetchone()[0] == len(items)
    db.close()
    version = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))["workspace"]["package"]["version"]
    (output / "package.json").write_text(json.dumps({"version": version, "architecture":"x64", "catalog_items":len(items), "personal_data":False, "runtime":"VC143 x64 app-local", "files":[p.relative_to(output).as_posix() for p in output.rglob("*") if p.is_file()]}, ensure_ascii=False, indent=2), encoding="utf-8")
    print(f"Clean package: {len(items)} items, no personal data, {output}")

if __name__ == "__main__":
    p = argparse.ArgumentParser()
    p.add_argument("--catalog", type=Path, default=ROOT / "target/release/data/nexus.sqlite3")
    p.add_argument("--runtime", type=Path, required=True)
    p.add_argument("--output", type=Path, default=ROOT / ".local/installer-payload")
    a = p.parse_args()
    prepare(a.catalog.resolve(), a.runtime.resolve(), a.output.resolve())
