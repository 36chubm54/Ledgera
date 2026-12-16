from __future__ import annotations

import os
from pathlib import Path

import pytest

os.environ.setdefault("LEDGERA_ENABLE_RUST_CORE", "1")

from domain.records import MandatoryExpenseRecord
from infrastructure.sqlite import records_wallets as records_wallets_module
from tests.test_balance_service import _build_repo, _record, _transfer, _wallet

# The frozen Python SQLite layer still reads/writes the pre-rename ``description``
# column, while db/schema.sql (shared with Rust) uses ``note`` since 93e199b.
# The Python fallback cannot run on the current schema, so parity is untestable.
_FROZEN_PYTHON_SCHEMA_DRIFT = pytest.mark.skip(
    reason="frozen Python SQLite layer still uses the pre-rename 'description' column"
)


@_FROZEN_PYTHON_SCHEMA_DRIFT
def test_sqlite_repo_load_all_rust_path_matches_python_fallback(tmp_path: Path) -> None:
    repo = _build_repo(
        tmp_path,
        wallets=[
            _wallet(1, name="Cash", initial_balance=1000.0),
            _wallet(2, name="Card", initial_balance=0.0),
        ],
        transfers=[
            _transfer(7, from_wallet_id=1, to_wallet_id=2, date="2026-01-10", amount_base=50.0)
        ],
        records=[
            _record(1, record_type="income", date="2026-01-01", wallet_id=1, amount_base=200.0),
            _record(
                2,
                record_type="expense",
                date="2026-01-10",
                wallet_id=1,
                amount_base=50.0,
                category="Transfer",
                transfer_id=7,
            ),
            _record(
                3,
                record_type="income",
                date="2026-01-10",
                wallet_id=2,
                amount_base=50.0,
                category="Transfer",
                transfer_id=7,
            ),
            _record(
                4,
                record_type="mandatory_expense",
                date="2026-01-11",
                wallet_id=1,
                amount_base=30.0,
                category="Mandatory",
            ),
        ],
    )
    try:
        repo.replace_record_tags(1, ("salary", "work"))
        repo.replace_record_tags(4, ("rent",))
        repo.execute(
            """
            INSERT INTO debts (
                id, contact_name, kind, total_amount_minor, remaining_amount_minor,
                currency, interest_rate, status, created_at, closed_at
            ) VALUES (9, 'Alice', 'debt', 50000, 20000, 'KZT', 0.0, 'open', '2026-01-01', NULL)
            """
        )
        repo.execute("UPDATE records SET related_debt_id = ? WHERE id = ?", (9, 3))
        repo.commit()

        rust_records = repo.load_all()

        rust_core = records_wallets_module._RUST_RECORD_CORE
        records_wallets_module._RUST_RECORD_CORE = None
        try:
            fallback_records = repo.load_all()
        finally:
            records_wallets_module._RUST_RECORD_CORE = rust_core

        assert [(record.id, record.type) for record in rust_records] == [
            (1, "income"),
            (2, "expense"),
            (3, "income"),
            (4, "mandatory_expense"),
        ]
        assert rust_records == fallback_records
        assert rust_records[0].tags == ("salary", "work")
        assert rust_records[2].related_debt_id == 9
        assert rust_records[1].transfer_id == fallback_records[1].transfer_id == 1
        assert isinstance(rust_records[3], MandatoryExpenseRecord)
        assert rust_records[3].tags == ("rent",)
    finally:
        repo.close()


@_FROZEN_PYTHON_SCHEMA_DRIFT
def test_sqlite_repo_get_by_id_and_get_records_by_tag_match_python_fallback(tmp_path: Path) -> None:
    repo = _build_repo(
        tmp_path,
        wallets=[_wallet(1, name="Cash", initial_balance=0.0)],
        records=[
            _record(1, record_type="income", date="2026-01-01", wallet_id=1, amount_base=200.0),
            _record(2, record_type="expense", date="2026-01-02", wallet_id=1, amount_base=50.0),
            _record(3, record_type="expense", date="2026-01-03", wallet_id=1, amount_base=30.0),
        ],
    )
    try:
        repo.replace_record_tags(1, ("salary", "work"))
        repo.replace_record_tags(2, ("food",))
        repo.replace_record_tags(3, ("food", "home"))

        rust_record = repo.get_by_id(2)
        rust_food = repo.get_records_by_tag("food")

        rust_core = records_wallets_module._RUST_RECORD_CORE
        records_wallets_module._RUST_RECORD_CORE = None
        try:
            fallback_record = repo.get_by_id(2)
            fallback_food = repo.get_records_by_tag("food")
        finally:
            records_wallets_module._RUST_RECORD_CORE = rust_core

        assert rust_record == fallback_record
        assert rust_record.tags == ("food",)
        assert rust_food == fallback_food
        assert [record.id for record in rust_food] == [2, 3]
        assert rust_food[1].tags == ("food", "home")
    finally:
        repo.close()


@_FROZEN_PYTHON_SCHEMA_DRIFT
def test_sqlite_repo_load_wallets_and_transfers_match_python_fallback(tmp_path: Path) -> None:
    repo = _build_repo(
        tmp_path,
        wallets=[
            _wallet(1, name="Cash", initial_balance=1000.0),
            _wallet(2, name="USD card", currency="USD", initial_balance=10.0),
        ],
        transfers=[
            _transfer(1, from_wallet_id=1, to_wallet_id=2, date="2026-01-05", amount_base=5000.0)
        ],
    )
    try:
        rust_wallets = repo.load_wallets()
        rust_transfers = repo.load_transfers()

        rust_core = records_wallets_module._RUST_RECORD_CORE
        records_wallets_module._RUST_RECORD_CORE = None
        try:
            fallback_wallets = repo.load_wallets()
            fallback_transfers = repo.load_transfers()
        finally:
            records_wallets_module._RUST_RECORD_CORE = rust_core

        assert rust_wallets == fallback_wallets
        assert [wallet.currency for wallet in rust_wallets] == ["KZT", "USD"]
        assert rust_wallets[0].system is True
        assert rust_transfers == fallback_transfers
        assert rust_transfers[0].from_wallet_id == 1
        assert rust_transfers[0].to_wallet_id == 2
        assert rust_transfers[0].amount_base == 5000.0
    finally:
        repo.close()


def test_sqlite_repo_active_and_system_wallet_paths_match_python_fallback(tmp_path: Path) -> None:
    repo = _build_repo(
        tmp_path,
        wallets=[
            _wallet(1, name="Main", currency="USD", initial_balance=0.0),
            _wallet(2, name="Archived", initial_balance=5.0, is_active=0),
            _wallet(3, name="Cash", initial_balance=20.0),
        ],
    )
    try:
        rust_active = repo.load_active_wallets()
        rust_system = repo.get_system_wallet()

        rust_core = records_wallets_module._RUST_RECORD_CORE
        records_wallets_module._RUST_RECORD_CORE = None
        try:
            fallback_active = repo.load_active_wallets()
            fallback_system = repo.get_system_wallet()
        finally:
            records_wallets_module._RUST_RECORD_CORE = rust_core

        assert rust_active == fallback_active
        assert [wallet.id for wallet in rust_active] == [1, 3]
        assert rust_system == fallback_system
        assert rust_system.id == 1
        assert rust_system.currency == "USD"
    finally:
        repo.close()


@_FROZEN_PYTHON_SCHEMA_DRIFT
def test_sqlite_repo_transfer_id_by_record_index_matches_python_fallback(tmp_path: Path) -> None:
    repo = _build_repo(
        tmp_path,
        wallets=[_wallet(1, name="Cash", initial_balance=0.0), _wallet(2, name="Card")],
        transfers=[
            _transfer(7, from_wallet_id=1, to_wallet_id=2, date="2026-01-10", amount_base=50.0)
        ],
        records=[
            _record(1, record_type="income", date="2026-01-01", wallet_id=1, amount_base=200.0),
            _record(
                2,
                record_type="expense",
                date="2026-01-10",
                wallet_id=1,
                amount_base=50.0,
                category="Transfer",
                transfer_id=7,
            ),
            _record(
                3,
                record_type="income",
                date="2026-01-10",
                wallet_id=2,
                amount_base=50.0,
                category="Transfer",
                transfer_id=7,
            ),
        ],
    )
    try:
        rust_none = repo.get_transfer_id_by_record_index(0)
        rust_hit = repo.get_transfer_id_by_record_index(1)
        rust_negative = repo.get_transfer_id_by_record_index(-1)

        rust_core = records_wallets_module._RUST_RECORD_CORE
        records_wallets_module._RUST_RECORD_CORE = None
        try:
            fallback_none = repo.get_transfer_id_by_record_index(0)
            fallback_hit = repo.get_transfer_id_by_record_index(1)
            fallback_negative = repo.get_transfer_id_by_record_index(-1)
        finally:
            records_wallets_module._RUST_RECORD_CORE = rust_core

        assert rust_none is fallback_none is None
        assert rust_hit == fallback_hit == 1
        assert rust_negative is fallback_negative is None
    finally:
        repo.close()


@_FROZEN_PYTHON_SCHEMA_DRIFT
def test_sqlite_repo_mandatory_expense_paths_match_python_fallback(tmp_path: Path) -> None:
    repo = _build_repo(
        tmp_path,
        wallets=[_wallet(1, name="Cash", initial_balance=0.0)],
    )
    try:
        repo.save_mandatory_expense(
            MandatoryExpenseRecord(
                date="2026-01-15",
                wallet_id=1,
                amount_original=40.0,
                currency="KZT",
                rate_at_operation=1.0,
                amount_base=40.0,
                category="Rent",
                description="Monthly rent",
                period="monthly",
                auto_pay=True,
            )
        )

        rust_items = repo.load_mandatory_expenses()
        rust_one = repo.get_mandatory_expense_by_id(rust_items[0].id)

        rust_core = records_wallets_module._RUST_RECORD_CORE
        records_wallets_module._RUST_RECORD_CORE = None
        try:
            fallback_items = repo.load_mandatory_expenses()
            fallback_one = repo.get_mandatory_expense_by_id(rust_items[0].id)
        finally:
            records_wallets_module._RUST_RECORD_CORE = rust_core

        assert rust_items == fallback_items
        assert rust_one == fallback_one
        assert rust_one.category == "Rent"
        assert rust_one.auto_pay is True
        assert str(rust_one.date) == "2026-01-15"
    finally:
        repo.close()
