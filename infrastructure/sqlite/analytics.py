from __future__ import annotations

from typing import Any

from app.data.query_models import (
    EXPENSE_RECORD_TYPES,
    GroupedAmount,
    MonthlyAmounts,
    MonthlySignedAmount,
    WalletOpeningBalance,
)
from infrastructure.sqlite.sql_money import minor_amount_expr, money_expr, signed_minor_amount_expr


def _placeholders(values: tuple[object, ...]) -> str:
    return ", ".join("?" for _ in values)


def _limit_clause(limit: int | None) -> str:
    return f"LIMIT {int(limit)}" if limit is not None else ""


class SQLiteAnalyticsMixin:
    """Read-only aggregates over records and wallets."""

    _conn: Any

    def load_wallet_opening_balances(
        self, wallet_id: int | None = None
    ) -> list[WalletOpeningBalance]:
        sql = f"""
            SELECT id, name, currency,
                   COALESCE({money_expr("initial_balance")}, 0.0) AS initial_balance
            FROM wallets
            WHERE is_active = 1
        """
        params: tuple[object, ...] = ()
        if wallet_id is not None:
            sql += " AND id = ?"
            params = (int(wallet_id),)
        sql += " ORDER BY id"
        return [
            WalletOpeningBalance(
                wallet_id=int(row[0]),
                name=str(row[1]),
                currency=str(row[2]),
                initial_balance=float(row[3]),
            )
            for row in self._conn.execute(sql, params).fetchall()
        ]

    def sum_signed_amount_base_minor(
        self,
        *,
        wallet_id: int | None = None,
        start_date: str | None = None,
        end_date: str | None = None,
        exclude_transfers: bool = False,
    ) -> int:
        clauses: list[str] = []
        params: list[object] = []
        if wallet_id is not None:
            clauses.append("wallet_id = ?")
            params.append(int(wallet_id))
        if exclude_transfers:
            clauses.append("transfer_id IS NULL")
        if start_date is not None:
            clauses.append("date >= ?")
            params.append(str(start_date))
        if end_date is not None:
            clauses.append("date <= ?")
            params.append(str(end_date))
        where = f"WHERE {' AND '.join(clauses)}" if clauses else ""
        row = self._conn.execute(
            f"""
            SELECT COALESCE(SUM({signed_minor_amount_expr("amount_base")}), 0)
            FROM records
            {where}
            """,
            tuple(params),
        ).fetchone()
        return int(row[0] or 0) if row is not None else 0

    def sum_amount_base_minor(
        self,
        record_types: tuple[str, ...],
        *,
        start_date: str | None = None,
        end_date: str | None = None,
        category: str | None = None,
        tag: str | None = None,
    ) -> int:
        """Sum of non-transfer records of the given types, optionally filtered."""
        types = tuple(str(value) for value in record_types)
        clauses = [f"type IN ({_placeholders(types)})", "transfer_id IS NULL"]
        params: list[object] = list(types)
        if category is not None:
            clauses.append("category = ?")
            params.append(str(category))
        if start_date is not None:
            clauses.append("date >= ?")
            params.append(str(start_date))
        if end_date is not None:
            clauses.append("date <= ?")
            params.append(str(end_date))
        if tag is not None:
            clauses.append(
                """EXISTS (
                    SELECT 1
                    FROM record_tags AS rt
                    JOIN tags AS t
                      ON t.id = rt.tag_id
                    WHERE rt.record_id = records.id
                      AND lower(t.name) = lower(?)
                )"""
            )
            params.append(str(tag))
        row = self._conn.execute(
            f"""
            SELECT COALESCE(SUM({minor_amount_expr("amount_base")}), 0)
            FROM records
            WHERE {" AND ".join(clauses)}
            """,
            tuple(params),
        ).fetchone()
        return int(row[0] or 0) if row is not None else 0

    def load_monthly_signed_amounts(self) -> list[MonthlySignedAmount]:
        rows = self._conn.execute(
            f"""
            SELECT
                strftime('%Y-%m', date) AS month,
                SUM({signed_minor_amount_expr("amount_base")}) AS signed_delta
            FROM records
            GROUP BY strftime('%Y-%m', date)
            ORDER BY month
            """
        ).fetchall()
        return [
            MonthlySignedAmount(month=str(row[0]), signed_minor=int(row[1] or 0)) for row in rows
        ]

    def load_monthly_amounts(
        self,
        start_date: str | None = None,
        end_date: str | None = None,
    ) -> list[MonthlyAmounts]:
        params: list[str] = []
        date_filter = "transfer_id IS NULL"
        if start_date is not None:
            date_filter += " AND date >= ?"
            params.append(str(start_date))
        if end_date is not None:
            date_filter += " AND date <= ?"
            params.append(str(end_date))
        expense_types = ", ".join(f"'{value}'" for value in EXPENSE_RECORD_TYPES)
        rows = self._conn.execute(
            f"""
            SELECT
                strftime('%Y-%m', date) AS month,
                COALESCE(SUM(CASE type WHEN 'income'
                    THEN {minor_amount_expr("amount_base")} ELSE 0 END), 0) AS income,
                COALESCE(SUM(CASE WHEN type IN ({expense_types})
                    THEN {minor_amount_expr("amount_base")} ELSE 0 END), 0) AS expenses
            FROM records
            WHERE {date_filter}
            GROUP BY strftime('%Y-%m', date)
            ORDER BY month
            """,
            tuple(params),
        ).fetchall()
        return [
            MonthlyAmounts(
                month=str(row[0]),
                income_minor=int(row[1] or 0),
                expenses_minor=int(row[2] or 0),
            )
            for row in rows
        ]

    def load_amounts_by_category(
        self,
        record_types: tuple[str, ...],
        start_date: str,
        end_date: str,
        *,
        limit: int | None = None,
    ) -> list[GroupedAmount]:
        types = tuple(str(value) for value in record_types)
        rows = self._conn.execute(
            f"""
            SELECT
                category,
                COALESCE(SUM({minor_amount_expr("amount_base")}), 0) AS total_base,
                COUNT(*) AS record_count
            FROM records
            WHERE type IN ({_placeholders(types)})
              AND transfer_id IS NULL
              AND date >= ? AND date <= ?
            GROUP BY category
            ORDER BY total_base DESC
            {_limit_clause(limit)}
            """,
            (*types, str(start_date), str(end_date)),
        ).fetchall()
        return [
            GroupedAmount(key=str(row[0]), total_minor=int(row[1] or 0), record_count=int(row[2]))
            for row in rows
        ]

    def load_expense_amounts_by_tag(
        self,
        start_date: str,
        end_date: str,
        *,
        limit: int | None = None,
    ) -> list[GroupedAmount]:
        types = EXPENSE_RECORD_TYPES
        rows = self._conn.execute(
            f"""
            SELECT
                t.name AS tag_name,
                COALESCE(t.color, '') AS color,
                COALESCE(SUM({minor_amount_expr("r.amount_base")}), 0) AS total_base,
                COUNT(DISTINCT r.id) AS record_count
            FROM records AS r
            JOIN record_tags AS rt
              ON rt.record_id = r.id
            JOIN tags AS t
              ON t.id = rt.tag_id
            WHERE r.type IN ({_placeholders(types)})
              AND r.transfer_id IS NULL
              AND r.date >= ? AND r.date <= ?
            GROUP BY t.id, t.name, t.color
            ORDER BY total_base DESC, t.name COLLATE NOCASE, t.name
            {_limit_clause(limit)}
            """,
            (*types, str(start_date), str(end_date)),
        ).fetchall()
        return [
            GroupedAmount(
                key=str(row[0]),
                color=str(row[1] or ""),
                total_minor=int(row[2] or 0),
                record_count=int(row[3]),
            )
            for row in rows
        ]

    def load_distinct_categories(self, record_type: str) -> list[str]:
        rows = self._conn.execute(
            """
            SELECT DISTINCT category
            FROM records
            WHERE type = ?
              AND transfer_id IS NULL
              AND length(trim(category)) > 0
            ORDER BY category COLLATE NOCASE, category
            """,
            (str(record_type),),
        ).fetchall()
        return [str(row[0]) for row in rows]

    def load_record_months(
        self,
        *,
        start_month: str | None = None,
        end_month: str | None = None,
        before_month: str | None = None,
    ) -> list[str]:
        """Distinct "YYYY-MM" months that have non-transfer records, ascending."""
        clauses = ["transfer_id IS NULL"]
        params: list[str] = []
        if start_month is not None:
            clauses.append("substr(date, 1, 7) >= ?")
            params.append(str(start_month))
        if end_month is not None:
            clauses.append("substr(date, 1, 7) <= ?")
            params.append(str(end_month))
        if before_month is not None:
            clauses.append("substr(date, 1, 7) < ?")
            params.append(str(before_month))
        rows = self._conn.execute(
            f"""
            SELECT DISTINCT substr(date, 1, 7) AS month
            FROM records
            WHERE {" AND ".join(clauses)}
            ORDER BY month ASC
            """,
            tuple(params),
        ).fetchall()
        return [str(row[0]) for row in rows]
