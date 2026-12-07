"""MetricsService computes financial metrics from records on demand."""

from __future__ import annotations

from dataclasses import dataclass

from app.data.protocols import AnalyticsRepositoryProtocol
from app.data.query_models import EXPENSE_RECORD_TYPES, INCOME_RECORD_TYPES, GroupedAmount


@dataclass(frozen=True)
class CategorySpend:
    """Aggregated spend or income for a single category."""

    category: str
    total_base: float
    record_count: int


@dataclass(frozen=True)
class TagSpend:
    """Aggregated expense allocation for a single tag."""

    tag: str
    total_base: float
    record_count: int
    color: str = ""


@dataclass(frozen=True)
class MonthlySummary:
    """Income, expenses, cashflow, and savings rate for a single calendar month."""

    month: str  # "YYYY-MM"
    income: float
    expenses: float
    cashflow: float  # income - expenses
    savings_rate: float  # cashflow / income * 100, or 0.0 if income == 0


class MetricsService:
    """
    MetricsService computes financial metrics from records on demand.

    Read-only analytical service. All metrics are derived live from
    the repository's record aggregates. Never writes to the database.

    """

    def __init__(self, repository: AnalyticsRepositoryProtocol) -> None:
        self._repo = repository

    def get_savings_rate(self, start_date: str, end_date: str) -> float:
        """
        Savings rate (%) for the date range [start_date, end_date].

        savings_rate = (income - expenses) / income * 100
        Returns 0.0 if income is zero (no division by zero).
        Transfer records excluded (transfer_id IS NULL).
        """
        income = self._sum_income(start_date, end_date)
        expenses = self._sum_expenses(start_date, end_date)
        if income <= 0.0:
            return 0.0
        return round((income - expenses) / income * 100, 2)

    def get_burn_rate(self, start_date: str, end_date: str) -> float:
        """
        Average daily expense (base currency) for the date range [start_date, end_date].

        burn_rate = total_expenses / number_of_days_in_range
        Transfer records excluded (transfer_id IS NULL).
        Returns 0.0 if range is empty.
        """
        from domain.validation import parse_ymd

        d_start = parse_ymd(start_date)
        d_end = parse_ymd(end_date)
        days = (d_end - d_start).days + 1
        if days <= 0:
            return 0.0
        expenses = self._sum_expenses(start_date, end_date)
        return round(expenses / days, 2)

    def get_spending_by_category(
        self,
        start_date: str,
        end_date: str,
        *,
        limit: int | None = None,
    ) -> list[CategorySpend]:
        """
        Total expenses per category, sorted by total descending.

        Includes type IN ('expense', 'mandatory_expense').
        Excludes Transfer records (transfer_id IS NULL).
        Optional limit truncates the result list.
        """
        rows = self._repo.load_amounts_by_category(
            EXPENSE_RECORD_TYPES, str(start_date), str(end_date), limit=limit
        )
        return [_category_spend(row) for row in rows]

    def get_income_by_category(
        self,
        start_date: str,
        end_date: str,
        *,
        limit: int | None = None,
    ) -> list[CategorySpend]:
        """
        Total income per category, sorted by total descending.

        Excludes Transfer records (transfer_id IS NULL).
        Optional limit truncates the result list.
        """
        rows = self._repo.load_amounts_by_category(
            INCOME_RECORD_TYPES, str(start_date), str(end_date), limit=limit
        )
        return [_category_spend(row) for row in rows]

    def get_spending_by_tag(
        self,
        start_date: str,
        end_date: str,
        *,
        limit: int | None = None,
    ) -> list[TagSpend]:
        """
        Total expenses per tag, sorted by total descending.

        Only expense and mandatory_expense records are included.
        Transfer-linked records are excluded.
        If a record has multiple tags, each tag receives the full record amount.
        Optional limit truncates the result list.
        """
        rows = self._repo.load_expense_amounts_by_tag(str(start_date), str(end_date), limit=limit)
        return [
            TagSpend(
                tag=row.key,
                color=row.color,
                total_base=round(float(row.total_minor) / 100.0, 2),
                record_count=row.record_count,
            )
            for row in rows
        ]

    def get_distinct_income_categories(self) -> list[str]:
        """
        Returns a list of distinct income categories (excluding transfers).
        """
        return self._repo.load_distinct_categories("income")

    def get_distinct_expense_categories(self) -> list[str]:
        """
        Returns a list of distinct expense categories (excluding transfers).
        """
        return self._repo.load_distinct_categories("expense")

    def get_distinct_mandatory_expense_categories(self) -> list[str]:
        """
        Returns a list of distinct mandatory expense categories (excluding transfers).
        """
        return self._repo.load_distinct_categories("mandatory_expense")

    def get_top_expense_categories(
        self,
        start_date: str,
        end_date: str,
        *,
        top_n: int = 5,
    ) -> list[CategorySpend]:
        """
        Top N expense categories by total spend, descending.

        Convenience wrapper around get_spending_by_category with a fixed limit.
        """
        return self.get_spending_by_category(start_date, end_date, limit=top_n)

    def get_monthly_summary(
        self,
        start_date: str | None = None,
        end_date: str | None = None,
    ) -> list[MonthlySummary]:
        """
        Per-month income, expenses, cashflow, and savings rate.

        Transfer records excluded (transfer_id IS NULL).
        Optional date range filter.
        Returns list sorted by month ascending.
        """
        result: list[MonthlySummary] = []
        for row in self._repo.load_monthly_amounts(start_date, end_date):
            income = round(float(row.income_minor) / 100.0, 2)
            expenses = round(float(row.expenses_minor) / 100.0, 2)
            cashflow = round(income - expenses, 2)
            savings_rate = round(cashflow / income * 100, 2) if income > 0 else 0.0
            result.append(
                MonthlySummary(
                    month=row.month,
                    income=income,
                    expenses=expenses,
                    cashflow=cashflow,
                    savings_rate=savings_rate,
                )
            )
        return result

    def _sum_income(self, start_date: str, end_date: str) -> float:
        """Total income (KZT) in [start_date, end_date], transfers excluded."""
        total_minor = self._repo.sum_amount_base_minor(
            INCOME_RECORD_TYPES, start_date=str(start_date), end_date=str(end_date)
        )
        return float(total_minor) / 100.0

    def _sum_expenses(self, start_date: str, end_date: str) -> float:
        """Total expenses (KZT) in [start_date, end_date], transfers excluded."""
        total_minor = self._repo.sum_amount_base_minor(
            EXPENSE_RECORD_TYPES, start_date=str(start_date), end_date=str(end_date)
        )
        return float(total_minor) / 100.0


def _category_spend(row: GroupedAmount) -> CategorySpend:
    return CategorySpend(
        category=row.key,
        total_base=round(float(row.total_minor) / 100.0, 2),
        record_count=row.record_count,
    )
