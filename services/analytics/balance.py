from __future__ import annotations

from dataclasses import dataclass

from app.data.protocols import AnalyticsRepositoryProtocol
from app.data.query_models import EXPENSE_RECORD_TYPES
from services.support.currency import convert_money_to_base


@dataclass(frozen=True)
class WalletBalance:
    """Balance snapshot for a single wallet."""

    wallet_id: int
    name: str
    currency: str
    balance: float


@dataclass(frozen=True)
class CashflowResult:
    """Cashflow summary for a closed date range."""

    income: float
    expenses: float
    cashflow: float


class BalanceService:
    """
    Read-only analytical service.
    Derives all financial state from records + initial_balance.
    Never writes to the database.
    """

    def __init__(self, repository: AnalyticsRepositoryProtocol, currency_service=None) -> None:
        self._repo = repository
        self._currency = currency_service

    def get_wallet_balance(self, wallet_id: int, date: str | None = None) -> float:
        """
        Balance of a single wallet up to `date` (inclusive).
        If `date` is None, balance is computed over the full history.
        """
        initial = self._get_initial_balance(wallet_id)
        delta = self._sum_signed_records(wallet_id=wallet_id, up_to_date=date)
        return initial + delta

    def get_wallet_balances(self, date: str | None = None) -> list[WalletBalance]:
        """
        Balance snapshot for every active wallet up to `date`.
        Returns a list sorted by wallet_id.
        """
        wallets = self._repo.load_wallet_opening_balances()
        result: list[WalletBalance] = []
        for wallet in wallets:
            delta = self._sum_signed_records(wallet_id=wallet.wallet_id, up_to_date=date)
            balance = (
                convert_money_to_base(
                    wallet.initial_balance,
                    wallet.currency,
                    self._currency,
                )
                + delta
            )
            result.append(
                WalletBalance(
                    wallet_id=wallet.wallet_id,
                    name=wallet.name,
                    currency=wallet.currency,
                    balance=balance,
                )
            )
        return result

    def get_total_balance(self, date: str | None = None) -> float:
        """
        Net worth across all active wallets up to `date`.
        Transfers net to zero: each transfer = -expense + income on opposite wallets.
        """
        return sum(wallet.balance for wallet in self.get_wallet_balances(date=date))

    def get_cashflow(self, start_date: str, end_date: str) -> CashflowResult:
        """
        Income, expenses, and net cashflow for [start_date, end_date].
        Transfer-linked records are excluded to avoid double-counting.
        """
        income = self._sum_by_type("income", start_date, end_date)
        expenses = self._sum_by_type("expense", start_date, end_date)
        return CashflowResult(income=income, expenses=expenses, cashflow=income - expenses)

    def get_income(self, start_date: str, end_date: str) -> float:
        """Total income (excluding transfers) for [start_date, end_date]."""
        return self._sum_by_type("income", start_date, end_date)

    def get_expenses(self, start_date: str, end_date: str) -> float:
        """Total expenses (excluding transfers) for [start_date, end_date]."""
        return self._sum_by_type("expense", start_date, end_date)

    def _get_initial_balance(self, wallet_id: int) -> float:
        wallets = self._repo.load_wallet_opening_balances(int(wallet_id))
        if not wallets:
            return 0.0
        wallet = wallets[0]
        return convert_money_to_base(wallet.initial_balance, wallet.currency, self._currency)

    def _sum_signed_records(
        self,
        *,
        wallet_id: int,
        up_to_date: str | None,
    ) -> float:
        """
        SUM of signed amount_base for a wallet, optionally filtered to date <= up_to_date.
        Sign: income -> +amount_base, expense/mandatory_expense -> -amount_base.
        """
        total_minor = self._repo.sum_signed_amount_base_minor(
            wallet_id=int(wallet_id),
            end_date=None if up_to_date is None else str(up_to_date),
        )
        return float(total_minor) / 100.0

    def _sum_by_type(self, record_type: str, start_date: str, end_date: str) -> float:
        """
        SUM of amount_base for a given type in [start_date, end_date].
        Transfer-linked records are excluded.
        For 'expense', also includes mandatory_expense type.
        """
        record_types = EXPENSE_RECORD_TYPES if record_type == "expense" else (str(record_type),)
        total_minor = self._repo.sum_amount_base_minor(
            record_types,
            start_date=str(start_date),
            end_date=str(end_date),
        )
        return float(total_minor) / 100.0
