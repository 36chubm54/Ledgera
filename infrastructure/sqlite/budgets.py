from __future__ import annotations

from typing import Any

from app.data.query_models import NewBudget
from domain.budget import Budget

_BUDGET_COLUMNS = """
    id, category, start_date, end_date,
    limit_base, limit_base_minor, include_mandatory, scope_type, scope_value
"""


def _budget_from_row(row: Any) -> Budget:
    return Budget(
        id=int(row[0]),
        category=str(row[1]),
        start_date=str(row[2]),
        end_date=str(row[3]),
        limit_base=float(row[4]),
        limit_base_minor=int(row[5]),
        include_mandatory=bool(row[6]),
        scope_type=str(row[7]),
        scope_value=str(row[8]),
    )


class SQLiteBudgetsMixin:
    _conn: Any

    def create_budget(self, budget: NewBudget) -> int:
        with self._conn:
            cursor = self._conn.execute(
                """
                INSERT INTO budgets (
                    category, scope_type, scope_value,
                    start_date, end_date, limit_base, limit_base_minor, include_mandatory
                )
                VALUES (?, ?, ?, ?, ?, ?, ?, ?)
                """,
                (
                    str(budget.category),
                    str(budget.scope_type),
                    str(budget.scope_value),
                    str(budget.start_date),
                    str(budget.end_date),
                    float(budget.limit_base),
                    int(budget.limit_base_minor),
                    int(bool(budget.include_mandatory)),
                ),
            )
            budget_id = cursor.lastrowid
        if budget_id is None:
            raise RuntimeError("Failed to retrieve inserted budget id")
        return int(budget_id)

    def load_budgets(self) -> list[Budget]:
        rows = self._conn.execute(
            f"""
            SELECT {_BUDGET_COLUMNS}
            FROM budgets
            ORDER BY start_date DESC, category ASC, id DESC
            """
        ).fetchall()
        return [_budget_from_row(row) for row in rows]

    def get_budget(self, budget_id: int) -> Budget | None:
        row = self._conn.execute(
            f"SELECT {_BUDGET_COLUMNS} FROM budgets WHERE id = ?",
            (int(budget_id),),
        ).fetchone()
        return None if row is None else _budget_from_row(row)

    def delete_budget(self, budget_id: int) -> bool:
        with self._conn:
            cursor = self._conn.execute("DELETE FROM budgets WHERE id = ?", (int(budget_id),))
        return int(cursor.rowcount or 0) > 0

    def update_budget_limit(self, budget_id: int, limit_base: float, limit_minor: int) -> bool:
        with self._conn:
            cursor = self._conn.execute(
                "UPDATE budgets SET limit_base = ?, limit_base_minor = ? WHERE id = ?",
                (float(limit_base), int(limit_minor), int(budget_id)),
            )
        return int(cursor.rowcount or 0) > 0

    def find_overlapping_budget(
        self,
        scope_type: str,
        scope_value: str,
        start_date: str,
        end_date: str,
        *,
        exclude_id: int | None = None,
    ) -> Budget | None:
        params: list[object] = [str(scope_type), str(scope_value), str(end_date), str(start_date)]
        exclude_clause = ""
        if exclude_id is not None:
            exclude_clause = "AND id != ?"
            params.append(int(exclude_id))
        row = self._conn.execute(
            f"""
            SELECT {_BUDGET_COLUMNS}
            FROM budgets
            WHERE scope_type = ?
              AND scope_value = ?
              AND start_date <= ?
              AND end_date >= ?
              {exclude_clause}
            LIMIT 1
            """,
            tuple(params),
        ).fetchone()
        return None if row is None else _budget_from_row(row)

    def replace_budgets(self, budgets: list[Budget]) -> None:
        with self._conn:
            self._conn.execute("DELETE FROM budgets")
            for budget in sorted(budgets, key=lambda item: int(item.id)):
                self._conn.execute(
                    """
                    INSERT INTO budgets (
                        id, category, start_date, end_date,
                        limit_base, limit_base_minor, include_mandatory, scope_type, scope_value
                    )
                    VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
                    """,
                    (
                        int(budget.id),
                        str(budget.category),
                        str(budget.start_date),
                        str(budget.end_date),
                        float(budget.limit_base),
                        int(budget.limit_base_minor),
                        int(bool(budget.include_mandatory)),
                        str(budget.scope_type),
                        str(budget.scope_value),
                    ),
                )
            self._conn.execute("DELETE FROM sqlite_sequence WHERE name = ?", ("budgets",))
            if budgets:
                self._conn.execute(
                    "INSERT INTO sqlite_sequence(name, seq) VALUES(?, ?)",
                    ("budgets", max(int(budget.id) for budget in budgets)),
                )
