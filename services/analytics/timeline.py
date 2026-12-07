"""TimelineService builds historical net worth timeline from financial records."""

from __future__ import annotations

from dataclasses import dataclass

from app.data.protocols import AnalyticsRepositoryProtocol
from services.support.currency import convert_money_to_base


@dataclass(frozen=True)
class MonthlyNetWorth:
    """Net worth snapshot at the end of a calendar month."""

    month: str  # "YYYY-MM"
    balance: float


@dataclass(frozen=True)
class MonthlyCashflow:
    """Income, expenses, and net cashflow for a single calendar month."""

    month: str  # "YYYY-MM"
    income: float
    expenses: float
    cashflow: float  # income - expenses


@dataclass(frozen=True)
class MonthlyCumulative:
    """Cumulative income and expenses up to the end of each month."""

    month: str  # "YYYY-MM"
    cumulative_income: float
    cumulative_expenses: float


class TimelineService:
    """
    TimelineService builds historical net worth timeline from financial records.

    Read-only analytical service. Derives all timeline state from
    records + wallets.initial_balance. Never writes to the database.
    """

    def __init__(self, repository: AnalyticsRepositoryProtocol, currency_service=None) -> None:
        self._repo = repository
        self._currency = currency_service

    def get_net_worth_timeline(self) -> list[MonthlyNetWorth]:
        """
        Net worth (KZT) at the end of each month across all active wallets.

        Calculation:
          base = SUM(wallets.initial_balance) for active wallets
          monthly signed delta = SUM(CASE type WHEN 'income' THEN amount_base ELSE -amount_base END)
          running balance = base + cumulative signed delta

        Transfer records are included: expense (sender) and income (receiver) net to zero
        across all wallets — no distortion for total net worth.

        Returns list sorted by month ascending. Empty list if no records.
        """
        base = self._get_total_initial_balance()

        result: list[MonthlyNetWorth] = []
        running_minor = 0
        for monthly in self._repo.load_monthly_signed_amounts():
            running_minor += monthly.signed_minor
            result.append(
                MonthlyNetWorth(
                    month=monthly.month,
                    balance=round(base + float(running_minor) / 100.0, 2),
                )
            )
        return result

    def get_monthly_cashflow(
        self,
        start_date: str | None = None,
        end_date: str | None = None,
    ) -> list[MonthlyCashflow]:
        """
        Income, expenses, and net cashflow per calendar month.

        Transfer records are excluded (transfer_id IS NULL) to avoid double-counting:
        a transfer is not real income or expense — it's money movement between wallets.

        Optional date range filter: start_date / end_date in "YYYY-MM-DD" format.
        Returns list sorted by month ascending.
        """
        return [
            MonthlyCashflow(
                month=row.month,
                income=round(float(row.income_minor) / 100.0, 2),
                expenses=round(float(row.expenses_minor) / 100.0, 2),
                cashflow=round((float(row.income_minor) - float(row.expenses_minor)) / 100.0, 2),
            )
            for row in self._repo.load_monthly_amounts(start_date, end_date)
        ]

    def get_cumulative_income_expense(self) -> list[MonthlyCumulative]:
        """
        Cumulative income and expenses over time (running totals per month).

        Transfer records excluded (transfer_id IS NULL).
        Useful for charts showing where total income/expense lines cross.
        Returns list sorted by month ascending.
        """
        result: list[MonthlyCumulative] = []
        income_minor = 0
        expenses_minor = 0
        for row in self._repo.load_monthly_amounts():
            income_minor += row.income_minor
            expenses_minor += row.expenses_minor
            result.append(
                MonthlyCumulative(
                    month=row.month,
                    cumulative_income=round(float(income_minor) / 100.0, 2),
                    cumulative_expenses=round(float(expenses_minor) / 100.0, 2),
                )
            )
        return result

    def _get_total_initial_balance(self) -> float:
        """SUM of initial_balance across all active wallets."""
        total = 0.0
        for wallet in self._repo.load_wallet_opening_balances():
            total += convert_money_to_base(wallet.initial_balance, wallet.currency, self._currency)
        return round(total, 2)
