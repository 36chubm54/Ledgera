"""Storage-agnostic read models returned by repository query methods.

Amounts are in minor units (cents) unless the field name says otherwise, so
services can do exact arithmetic without knowing how a backend stores money.
"""

from __future__ import annotations

from dataclasses import dataclass

EXPENSE_RECORD_TYPES: tuple[str, ...] = ("expense", "mandatory_expense")
INCOME_RECORD_TYPES: tuple[str, ...] = ("income",)


@dataclass(frozen=True)
class WalletOpeningBalance:
    """Initial balance of an active wallet, in the wallet's own currency."""

    wallet_id: int
    name: str
    currency: str
    initial_balance: float


@dataclass(frozen=True)
class MonthlyAmounts:
    """Income and expense totals of one calendar month (transfers excluded)."""

    month: str  # "YYYY-MM"
    income_minor: int
    expenses_minor: int


@dataclass(frozen=True)
class MonthlySignedAmount:
    """Signed (income minus expenses) total of one calendar month."""

    month: str  # "YYYY-MM"
    signed_minor: int


@dataclass(frozen=True)
class GroupedAmount:
    """Total and record count of a group of records (a category or a tag)."""

    key: str
    total_minor: int
    record_count: int
    color: str = ""


@dataclass(frozen=True)
class NewBudget:
    """Fields of a budget that has not been stored yet."""

    category: str
    scope_type: str
    scope_value: str
    start_date: str
    end_date: str
    limit_base: float
    limit_base_minor: int
    include_mandatory: bool


@dataclass(frozen=True)
class AuditReferenceData:
    """Raw rows of every reference table, as plain dicts, for integrity audits."""

    wallet_rows: list[dict]
    transfer_rows: list[dict]
    mandatory_expense_rows: list[dict]
    debt_rows: list[dict]
    debt_payment_rows: list[dict]
    tag_rows: list[dict]
    record_tag_rows: list[dict]
    asset_rows: list[dict]
    asset_snapshot_rows: list[dict]
    goal_rows: list[dict]
