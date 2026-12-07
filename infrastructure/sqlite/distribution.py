from __future__ import annotations

import sqlite3
from typing import Any

from domain.distribution import (
    DistributionItem,
    DistributionNameConflictError,
    DistributionSubitem,
    FrozenDistributionRow,
)

_ITEM_COLUMNS = "id, name, group_name, sort_order, pct, pct_minor, is_active"
_SUBITEM_COLUMNS = "id, item_id, name, sort_order, pct, pct_minor, is_active"
_ITEM_UPDATABLE = {"name", "sort_order", "pct", "pct_minor"}
_SUBITEM_UPDATABLE = {"name", "sort_order", "pct", "pct_minor"}


def _item_from_row(row: Any) -> DistributionItem:
    return DistributionItem(
        id=int(row[0]),
        name=str(row[1]),
        group_name=str(row[2] or ""),
        sort_order=int(row[3]),
        pct=float(row[4]),
        pct_minor=int(row[5]),
        is_active=bool(row[6]),
    )


def _subitem_from_row(row: Any) -> DistributionSubitem:
    return DistributionSubitem(
        id=int(row[0]),
        item_id=int(row[1]),
        name=str(row[2]),
        sort_order=int(row[3]),
        pct=float(row[4]),
        pct_minor=int(row[5]),
        is_active=bool(row[6]),
    )


def _name_conflict(
    exc: sqlite3.IntegrityError, name: str, item_id: int | None
) -> DistributionNameConflictError | None:
    message = str(exc)
    if "distribution_items.name" in message:
        return DistributionNameConflictError(name)
    if "distribution_subitems.item_id, distribution_subitems.name" in message:
        return DistributionNameConflictError(name, item_id=item_id, is_subitem=True)
    return None


def _sort_key(value: DistributionItem | DistributionSubitem) -> tuple[int, str, int]:
    return (int(value.sort_order), str(value.name).casefold(), int(value.id))


class SQLiteDistributionMixin:
    _conn: Any

    def set_sqlite_sequence(self, table: str, seq: int | None = None) -> None: ...

    # Items -----------------------------------------------------------------

    def create_distribution_item(
        self, name: str, group_name: str, sort_order: int, pct: float, pct_minor: int
    ) -> int:
        try:
            with self._conn:
                cursor = self._conn.execute(
                    """
                    INSERT INTO distribution_items (name, group_name, sort_order, pct, pct_minor)
                    VALUES (?, ?, ?, ?, ?)
                    """,
                    (str(name), str(group_name), int(sort_order), float(pct), int(pct_minor)),
                )
                item_id = cursor.lastrowid
        except sqlite3.IntegrityError as exc:
            conflict = _name_conflict(exc, name, None)
            if conflict is None:
                raise ValueError(str(exc)) from exc
            raise conflict from exc
        if item_id is None:
            raise RuntimeError("Failed to retrieve inserted distribution item id")
        return int(item_id)

    def load_distribution_items(self, *, active_only: bool = True) -> list[DistributionItem]:
        where = "WHERE is_active = 1" if active_only else ""
        rows = self._conn.execute(
            f"""
            SELECT {_ITEM_COLUMNS}
            FROM distribution_items
            {where}
            ORDER BY sort_order ASC, name COLLATE NOCASE ASC, id ASC
            """
        ).fetchall()
        return [_item_from_row(row) for row in rows]

    def get_distribution_item(self, item_id: int) -> DistributionItem | None:
        row = self._conn.execute(
            f"SELECT {_ITEM_COLUMNS} FROM distribution_items WHERE id = ?",
            (int(item_id),),
        ).fetchone()
        return None if row is None else _item_from_row(row)

    def update_distribution_item(self, item_id: int, **fields: object) -> None:
        self._update_distribution_row(
            "distribution_items", _ITEM_UPDATABLE, int(item_id), None, fields
        )

    def delete_distribution_item(self, item_id: int) -> None:
        with self._conn:
            self._conn.execute("DELETE FROM distribution_items WHERE id = ?", (int(item_id),))

    # Subitems --------------------------------------------------------------

    def create_distribution_subitem(
        self, item_id: int, name: str, sort_order: int, pct: float, pct_minor: int
    ) -> int:
        try:
            with self._conn:
                cursor = self._conn.execute(
                    """
                    INSERT INTO distribution_subitems (item_id, name, sort_order, pct, pct_minor)
                    VALUES (?, ?, ?, ?, ?)
                    """,
                    (int(item_id), str(name), int(sort_order), float(pct), int(pct_minor)),
                )
                subitem_id = cursor.lastrowid
        except sqlite3.IntegrityError as exc:
            conflict = _name_conflict(exc, name, int(item_id))
            if conflict is None:
                raise ValueError(str(exc)) from exc
            raise conflict from exc
        if subitem_id is None:
            raise RuntimeError("Failed to retrieve inserted distribution subitem id")
        return int(subitem_id)

    def load_distribution_subitems(
        self, item_id: int, *, active_only: bool = True
    ) -> list[DistributionSubitem]:
        active_clause = "AND is_active = 1" if active_only else ""
        rows = self._conn.execute(
            f"""
            SELECT {_SUBITEM_COLUMNS}
            FROM distribution_subitems
            WHERE item_id = ? {active_clause}
            ORDER BY sort_order ASC, name COLLATE NOCASE ASC, id ASC
            """,
            (int(item_id),),
        ).fetchall()
        return [_subitem_from_row(row) for row in rows]

    def get_distribution_subitem(self, subitem_id: int) -> DistributionSubitem | None:
        row = self._conn.execute(
            f"SELECT {_SUBITEM_COLUMNS} FROM distribution_subitems WHERE id = ?",
            (int(subitem_id),),
        ).fetchone()
        return None if row is None else _subitem_from_row(row)

    def update_distribution_subitem(self, subitem_id: int, **fields: object) -> None:
        subitem = self.get_distribution_subitem(int(subitem_id))
        item_id = None if subitem is None else subitem.item_id
        self._update_distribution_row(
            "distribution_subitems", _SUBITEM_UPDATABLE, int(subitem_id), item_id, fields
        )

    def delete_distribution_subitem(self, subitem_id: int) -> None:
        with self._conn:
            self._conn.execute("DELETE FROM distribution_subitems WHERE id = ?", (int(subitem_id),))

    # Percentages -----------------------------------------------------------

    def sum_active_distribution_item_pct_minor(self) -> int:
        row = self._conn.execute(
            "SELECT COALESCE(SUM(pct_minor), 0) FROM distribution_items WHERE is_active = 1"
        ).fetchone()
        return int(row[0]) if row is not None else 0

    def sum_active_distribution_subitem_pct_minor(self, item_id: int) -> tuple[int, int]:
        """(sum of pct_minor, count) of active subitems of an item."""
        row = self._conn.execute(
            """
            SELECT COALESCE(SUM(pct_minor), 0), COUNT(*)
            FROM distribution_subitems
            WHERE item_id = ? AND is_active = 1
            """,
            (int(item_id),),
        ).fetchone()
        if row is None:
            return 0, 0
        return int(row[0]), int(row[1])

    def replace_distribution_structure(
        self,
        items: list[DistributionItem],
        subitems_by_item: dict[int, list[DistributionSubitem]],
    ) -> None:
        with self._conn:
            self._conn.execute("DELETE FROM distribution_subitems")
            self._conn.execute("DELETE FROM distribution_items")
            ordered_items = sorted(items, key=_sort_key)
            for item in ordered_items:
                self._conn.execute(
                    """
                    INSERT INTO distribution_items (
                        id, name, group_name, sort_order, pct, pct_minor, is_active
                    )
                    VALUES (?, ?, ?, ?, ?, ?, ?)
                    """,
                    (
                        int(item.id),
                        str(item.name),
                        str(item.group_name or ""),
                        int(item.sort_order),
                        float(item.pct),
                        int(item.pct_minor),
                        int(bool(item.is_active)),
                    ),
                )
            for item in ordered_items:
                for subitem in sorted(subitems_by_item.get(int(item.id), []), key=_sort_key):
                    self._conn.execute(
                        """
                        INSERT INTO distribution_subitems (
                            id, item_id, name, sort_order, pct, pct_minor, is_active
                        )
                        VALUES (?, ?, ?, ?, ?, ?, ?)
                        """,
                        (
                            int(subitem.id),
                            int(subitem.item_id),
                            str(subitem.name),
                            int(subitem.sort_order),
                            float(subitem.pct),
                            int(subitem.pct_minor),
                            int(bool(subitem.is_active)),
                        ),
                    )
            if items:
                self.set_sqlite_sequence(
                    "distribution_items",
                    max(int(item.id) for item in items),
                )
            if any(subitems_by_item.values()):
                self.set_sqlite_sequence(
                    "distribution_subitems",
                    max(
                        int(subitem.id)
                        for subitems in subitems_by_item.values()
                        for subitem in subitems
                    ),
                )

    # Snapshots (fixed months) ----------------------------------------------

    def get_distribution_snapshot_flags(self, month: str) -> tuple[bool, bool] | None:
        """(is_negative, auto_fixed) of a fixed month, or None if not fixed."""
        row = self._conn.execute(
            "SELECT is_negative, auto_fixed FROM distribution_snapshots WHERE month = ?",
            (str(month),),
        ).fetchone()
        if row is None:
            return None
        return bool(row[0]), bool(row[1])

    def save_distribution_snapshot(self, row: FrozenDistributionRow) -> None:
        with self._conn:
            self._conn.execute(
                """
                INSERT OR REPLACE INTO distribution_snapshots (month, is_negative, auto_fixed)
                VALUES (?, ?, ?)
                """,
                (row.month, int(row.is_negative), int(bool(row.auto_fixed))),
            )
            self._conn.execute(
                "DELETE FROM distribution_snapshot_values WHERE snapshot_month = ?",
                (row.month,),
            )
            self._insert_distribution_snapshot_values(row)

    def delete_distribution_snapshot(self, month: str) -> None:
        with self._conn:
            self._conn.execute("DELETE FROM distribution_snapshots WHERE month = ?", (str(month),))

    def load_distribution_snapshots(
        self,
        start_month: str | None = None,
        end_month: str | None = None,
    ) -> list[FrozenDistributionRow]:
        clauses: list[str] = []
        params: list[str] = []
        if start_month is not None:
            clauses.append("month >= ?")
            params.append(str(start_month))
        if end_month is not None:
            clauses.append("month <= ?")
            params.append(str(end_month))
        where_clause = f"WHERE {' AND '.join(clauses)}" if clauses else ""
        snapshot_rows = self._conn.execute(
            f"""
            SELECT month, is_negative, auto_fixed
            FROM distribution_snapshots
            {where_clause}
            ORDER BY month ASC
            """,
            tuple(params),
        ).fetchall()
        if not snapshot_rows:
            return []

        value_rows = self._conn.execute(
            f"""
            SELECT snapshot_month, column_key, column_label, column_order, value_text
            FROM distribution_snapshot_values
            WHERE snapshot_month IN (
                SELECT month FROM distribution_snapshots
                {where_clause}
            )
            ORDER BY snapshot_month ASC, column_order ASC
            """,
            tuple(params),
        ).fetchall()

        values_by_month: dict[str, dict[str, str]] = {}
        headings_by_month: dict[str, dict[str, str]] = {}
        order_by_month: dict[str, list[str]] = {}
        for snapshot_month, column_key, column_label, _column_order, value_text in value_rows:
            month_key = str(snapshot_month)
            values_by_month.setdefault(month_key, {})[str(column_key)] = str(value_text)
            headings_by_month.setdefault(month_key, {})[str(column_key)] = str(column_label)
            order_by_month.setdefault(month_key, []).append(str(column_key))

        return [
            FrozenDistributionRow(
                month=str(month_value),
                column_order=tuple(order_by_month.get(str(month_value), [])),
                headings_by_column=dict(headings_by_month.get(str(month_value), {})),
                values_by_column=dict(values_by_month.get(str(month_value), {})),
                is_negative=bool(is_negative),
                auto_fixed=bool(auto_fixed),
            )
            for month_value, is_negative, auto_fixed in snapshot_rows
        ]

    def replace_distribution_snapshots(self, rows: list[FrozenDistributionRow]) -> None:
        with self._conn:
            self._conn.execute("DELETE FROM distribution_snapshot_values")
            self._conn.execute("DELETE FROM distribution_snapshots")
            for frozen_row in sorted(rows, key=lambda item: item.month):
                self._conn.execute(
                    """
                    INSERT INTO distribution_snapshots (month, is_negative, auto_fixed)
                    VALUES (?, ?, ?)
                    """,
                    (frozen_row.month, int(frozen_row.is_negative), int(frozen_row.auto_fixed)),
                )
                self._insert_distribution_snapshot_values(frozen_row)

    # Internals -------------------------------------------------------------

    def _insert_distribution_snapshot_values(self, row: FrozenDistributionRow) -> None:
        for column_index, column_id in enumerate(row.column_order):
            self._conn.execute(
                """
                INSERT INTO distribution_snapshot_values (
                    snapshot_month, column_key, column_label, column_order, value_text
                )
                VALUES (?, ?, ?, ?, ?)
                """,
                (
                    row.month,
                    column_id,
                    row.headings_by_column.get(column_id, column_id),
                    column_index,
                    row.values_by_column.get(column_id, "-"),
                ),
            )

    def _update_distribution_row(
        self,
        table: str,
        allowed: set[str],
        row_id: int,
        item_id: int | None,
        fields: dict[str, object],
    ) -> None:
        unknown = set(fields) - allowed
        if unknown:
            raise ValueError(f"Cannot update {table} fields: {sorted(unknown)}")
        if not fields:
            return
        columns = sorted(fields)
        assignments = ", ".join(f"{column} = ?" for column in columns)
        try:
            with self._conn:
                self._conn.execute(
                    f"UPDATE {table} SET {assignments} WHERE id = ?",
                    (*(fields[column] for column in columns), int(row_id)),
                )
        except sqlite3.IntegrityError as exc:
            conflict = _name_conflict(exc, str(fields.get("name", "")), item_id)
            if conflict is None:
                raise ValueError(str(exc)) from exc
            raise conflict from exc
