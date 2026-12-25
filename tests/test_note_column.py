"""The v3 schema calls the note column ``note``; ledgers made by 2.x call it ``description``."""

from __future__ import annotations

import re
import sqlite3
from pathlib import Path

import pytest

from domain.asset import Asset, AssetCategory
from domain.goal import Goal
from domain.records import ExpenseRecord, MandatoryExpenseRecord
from domain.transfers import Transfer
from domain.wallets import Wallet
from infrastructure.sqlite_repository import SQLiteRecordRepository

SCHEMA = Path(__file__).resolve().parents[1] / "db" / "schema.sql"
RENAMED_TABLES = ("transfers", "records", "assets", "goals", "mandatory_expenses")


def _schema_of_2x() -> str:
    """Today's schema with the old name; ``asset_snapshots`` always had ``note``."""
    schema = SCHEMA.read_text(encoding="utf-8")
    for table in RENAMED_TABLES:
        schema, count = re.subn(
            rf"(CREATE TABLE IF NOT EXISTS {table} \(.*?\n    )note( TEXT NOT NULL[^\n]*)",
            lambda match: match[1] + "description" + match[2].replace("(note)", "(description)"),
            schema,
            flags=re.DOTALL,
        )
        assert count == 1, table
    return schema


def _note_columns(db_path: Path) -> dict[str, set[str]]:
    with sqlite3.connect(db_path) as conn:
        return {
            table: {row[1] for row in conn.execute(f"PRAGMA table_info({table})")}
            & {"note", "description"}
            for table in RENAMED_TABLES
        }


@pytest.mark.parametrize("column", ["note", "description"])
def test_notes_round_trip_and_the_column_keeps_its_name(tmp_path: Path, column: str) -> None:
    db_path = tmp_path / "ledger.db"
    if column == "description":
        conn = sqlite3.connect(db_path)
        conn.executescript(_schema_of_2x())
        conn.close()

    repo = SQLiteRecordRepository(str(db_path), schema_path=str(SCHEMA))
    try:
        assert repo.note_column == column
        for wallet_id, name in ((1, "Cash"), (2, "Card")):
            repo.save_wallet(
                Wallet(
                    id=wallet_id,
                    name=name,
                    currency="KZT",
                    initial_balance=0.0,
                    system=wallet_id == 1,
                )
            )
        money = {
            "amount_original": 5.0,
            "currency": "KZT",
            "rate_at_operation": 1.0,
            "amount_base": 5.0,
        }
        repo.save_transfer(
            Transfer(
                id=1,
                from_wallet_id=1,
                to_wallet_id=2,
                date="2026-01-02",
                description="move",
                **money,
            )
        )
        repo.save(
            ExpenseRecord(
                date="2026-01-03", wallet_id=1, category="Food", description="lunch", **money
            )
        )
        repo.save_mandatory_expense(
            MandatoryExpenseRecord(
                wallet_id=1, category="Home", description="rent", period="monthly", **money
            )
        )
        repo.save_asset(
            Asset(
                id=1,
                name="Deposit",
                category=AssetCategory.BANK,
                currency="KZT",
                is_active=True,
                created_at="2026-01-01",
                description="reserve",
            )
        )
        repo.save_goal(
            Goal(
                id=1,
                title="Trip",
                target_amount_minor=100,
                currency="KZT",
                created_at="2026-01-01",
                description="sea",
            )
        )

        assert [item.description for item in repo.load_transfers()] == ["move"]
        assert [item.description for item in repo.load_all()] == ["lunch"]
        assert [item.description for item in repo.load_mandatory_expenses()] == ["rent"]
        assert [item.description for item in repo.load_assets()] == ["reserve"]
        assert [item.description for item in repo.load_goals()] == ["sea"]
    finally:
        repo.close()

    assert _note_columns(db_path) == {table: {column} for table in RENAMED_TABLES}
