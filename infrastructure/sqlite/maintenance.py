"""Bulk replace, id lookup and audit reads that used to live as SQL in services."""

from __future__ import annotations

from collections.abc import Iterator
from typing import Any

from app.data.query_models import AuditReferenceData
from domain.asset import Asset, AssetSnapshot
from domain.goal import Goal


class SQLiteMaintenanceMixin:
    _conn: Any

    def set_sqlite_sequence(self, table: str, seq: int | None = None) -> None: ...

    # Bulk replace ----------------------------------------------------------

    def replace_assets(self, assets: list[Asset], snapshots: list[AssetSnapshot]) -> None:
        with self._conn:
            self._conn.execute("DELETE FROM asset_snapshots")
            self._conn.execute("DELETE FROM assets")
            self._conn.execute("DELETE FROM sqlite_sequence WHERE name = ?", ("asset_snapshots",))
            self._conn.execute("DELETE FROM sqlite_sequence WHERE name = ?", ("assets",))
            for asset in sorted(assets, key=lambda item: int(item.id)):
                self._conn.execute(
                    """
                    INSERT INTO assets (
                        id, name, category, currency, is_active, created_at, description
                    )
                    VALUES (?, ?, ?, ?, ?, ?, ?)
                    """,
                    (
                        int(asset.id),
                        str(asset.name),
                        str(asset.category.value),
                        str(asset.currency).upper(),
                        int(bool(asset.is_active)),
                        str(asset.created_at),
                        str(asset.description or ""),
                    ),
                )
            for snapshot in sorted(snapshots, key=lambda item: int(item.id)):
                self._conn.execute(
                    """
                    INSERT INTO asset_snapshots (
                        id, asset_id, snapshot_date, value_minor, currency, note
                    )
                    VALUES (?, ?, ?, ?, ?, ?)
                    """,
                    (
                        int(snapshot.id),
                        int(snapshot.asset_id),
                        str(snapshot.snapshot_date),
                        int(snapshot.value_minor),
                        str(snapshot.currency).upper(),
                        str(snapshot.note or ""),
                    ),
                )
            if assets:
                self.set_sqlite_sequence("assets", max(int(asset.id) for asset in assets))
            if snapshots:
                self.set_sqlite_sequence(
                    "asset_snapshots", max(int(snapshot.id) for snapshot in snapshots)
                )

    def replace_goals(self, goals: list[Goal]) -> None:
        with self._conn:
            self._conn.execute("DELETE FROM goals")
            self._conn.execute("DELETE FROM sqlite_sequence WHERE name = ?", ("goals",))
            for goal in sorted(goals, key=lambda item: int(item.id)):
                self._conn.execute(
                    """
                    INSERT INTO goals (
                        id, title, target_amount_minor, currency, target_date,
                        is_completed, created_at, description
                    )
                    VALUES (?, ?, ?, ?, ?, ?, ?, ?)
                    """,
                    (
                        int(goal.id),
                        str(goal.title),
                        int(goal.target_amount_minor),
                        str(goal.currency).upper(),
                        str(goal.target_date) if goal.target_date else None,
                        int(bool(goal.is_completed)),
                        str(goal.created_at),
                        str(goal.description or ""),
                    ),
                )
            if goals:
                self.set_sqlite_sequence("goals", max(int(goal.id) for goal in goals))

    # Latest ids ------------------------------------------------------------

    def latest_debt_id(self) -> int | None:
        return self._latest_id("debts")

    def latest_debt_payment_id(self) -> int | None:
        return self._latest_id("debt_payments")

    def latest_record_id(self) -> int | None:
        return self._latest_id("records")

    def _latest_id(self, table: str) -> int | None:
        row = self._conn.execute(f"SELECT id FROM {table} ORDER BY id DESC LIMIT 1").fetchone()
        return None if row is None else int(row[0])

    # Audit reads -----------------------------------------------------------

    def load_audit_reference_data(self) -> AuditReferenceData:
        return AuditReferenceData(
            wallet_rows=self._dict_rows("SELECT id, system, is_active FROM wallets ORDER BY id"),
            transfer_rows=self._dict_rows(
                """
                SELECT
                    id,
                    from_wallet_id,
                    to_wallet_id,
                    date,
                    amount_original,
                    currency,
                    rate_at_operation,
                    amount_base
                FROM transfers
                ORDER BY id
                """
            ),
            mandatory_expense_rows=self._dict_rows(
                """
                SELECT id, amount_original, amount_base, category, description, date, auto_pay
                FROM mandatory_expenses
                ORDER BY id
                """
            ),
            debt_rows=self._dict_rows(
                """
                SELECT id, total_amount_minor, remaining_amount_minor, status
                FROM debts
                ORDER BY id
                """
            ),
            debt_payment_rows=self._dict_rows(
                """
                SELECT
                    id,
                    debt_id,
                    record_id,
                    operation_type,
                    principal_paid_minor,
                    is_write_off,
                    payment_date
                FROM debt_payments
                ORDER BY id
                """
            ),
            tag_rows=self._dict_rows(
                """
                SELECT id, name, color, usage_count, last_used_at
                FROM tags
                ORDER BY id
                """
            ),
            record_tag_rows=self._dict_rows(
                """
                SELECT record_id, tag_id
                FROM record_tags
                ORDER BY record_id, tag_id
                """
            ),
            asset_rows=self._dict_rows(
                """
                SELECT id, name, category, currency, is_active, created_at
                FROM assets
                ORDER BY id
                """
            ),
            asset_snapshot_rows=self._dict_rows(
                """
                SELECT id, asset_id, snapshot_date, value_minor, currency
                FROM asset_snapshots
                ORDER BY id
                """
            ),
            goal_rows=self._dict_rows(
                """
                SELECT id, title, target_amount_minor, currency, target_date, is_completed,
                       created_at
                FROM goals
                ORDER BY id
                """
            ),
        )

    def iter_audit_record_rows(self) -> Iterator[dict[str, Any]]:
        cursor = self._conn.execute(
            """
            SELECT
                id,
                type,
                date,
                wallet_id,
                transfer_id,
                related_debt_id,
                amount_original,
                currency,
                rate_at_operation,
                amount_base,
                category
            FROM records
            ORDER BY id
            """
        )
        while True:
            rows = cursor.fetchmany(1000)
            if not rows:
                break
            for row in rows:
                yield dict(row)

    def load_record_ids(self) -> set[int]:
        return {int(row[0]) for row in self._conn.execute("SELECT id FROM records").fetchall()}

    def load_record_debt_links(self) -> dict[int, int]:
        rows = self._conn.execute(
            """
            SELECT id, related_debt_id
            FROM records
            WHERE related_debt_id IS NOT NULL
            """
        ).fetchall()
        return {int(row[0]): int(row[1]) for row in rows}

    def _dict_rows(self, sql: str) -> list[dict[str, Any]]:
        return [dict(row) for row in self._conn.execute(sql).fetchall()]
