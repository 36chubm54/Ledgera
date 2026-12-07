from __future__ import annotations

import sqlite3
from collections.abc import Iterator
from contextlib import AbstractContextManager
from typing import Any, Protocol, runtime_checkable

from app.data.query_models import (
    AuditReferenceData,
    GroupedAmount,
    MonthlyAmounts,
    MonthlySignedAmount,
    NewBudget,
    WalletOpeningBalance,
)
from domain.asset import Asset, AssetSnapshot
from domain.budget import Budget
from domain.debt import Debt, DebtPayment
from domain.distribution import DistributionItem, DistributionSubitem, FrozenDistributionRow
from domain.goal import Goal
from domain.records import MandatoryExpenseRecord, Record
from domain.transfers import Transfer
from domain.wallets import Wallet


@runtime_checkable
class SchemaMetaRepository(Protocol):
    def get_schema_meta(self, key: str) -> str | None: ...

    def set_schema_meta(self, key: str, value: str) -> None: ...


@runtime_checkable
class TransactionalRepository(Protocol):
    def transaction(self) -> AbstractContextManager[Any]: ...


# Raw SQL access. Only infrastructure, bootstrap and tests should use these:
# business services depend on the named-operation protocols below instead, so
# that they can run on a storage other than SQLite.
@runtime_checkable
class SqlQueryRepository(Protocol):
    def query_all(self, sql: str, params: tuple = ()) -> list[Any]: ...

    def query_one(self, sql: str, params: tuple = ()) -> Any: ...

    def query_iter(
        self,
        sql: str,
        params: tuple = (),
        *,
        chunk_size: int = 1000,
    ) -> Iterator[Any]: ...


@runtime_checkable
class SqlMutationRepository(SqlQueryRepository, Protocol):
    def execute(self, sql: str, params: tuple = ()) -> None: ...

    def commit(self) -> None: ...

    def transaction(self) -> AbstractContextManager[Any]: ...

    def set_sqlite_sequence(self, table: str, seq: int | None = None) -> None: ...


@runtime_checkable
class SqliteSnapshotRepositoryProtocol(Protocol):
    def create_sqlite_snapshot(self) -> sqlite3.Connection: ...

    def restore_sqlite_snapshot(self, snapshot: sqlite3.Connection) -> None: ...


@runtime_checkable
class AnalyticsRepositoryProtocol(Protocol):
    """Aggregates over records and wallets used by analytics and planning."""

    def load_wallet_opening_balances(
        self, wallet_id: int | None = None
    ) -> list[WalletOpeningBalance]: ...

    def sum_signed_amount_base_minor(
        self,
        *,
        wallet_id: int | None = None,
        start_date: str | None = None,
        end_date: str | None = None,
        exclude_transfers: bool = False,
    ) -> int: ...

    def sum_amount_base_minor(
        self,
        record_types: tuple[str, ...],
        *,
        start_date: str | None = None,
        end_date: str | None = None,
        category: str | None = None,
        tag: str | None = None,
    ) -> int: ...

    def load_monthly_signed_amounts(self) -> list[MonthlySignedAmount]: ...

    def load_monthly_amounts(
        self,
        start_date: str | None = None,
        end_date: str | None = None,
    ) -> list[MonthlyAmounts]: ...

    def load_amounts_by_category(
        self,
        record_types: tuple[str, ...],
        start_date: str,
        end_date: str,
        *,
        limit: int | None = None,
    ) -> list[GroupedAmount]: ...

    def load_expense_amounts_by_tag(
        self,
        start_date: str,
        end_date: str,
        *,
        limit: int | None = None,
    ) -> list[GroupedAmount]: ...

    def load_distinct_categories(self, record_type: str) -> list[str]: ...

    def load_record_months(
        self,
        *,
        start_month: str | None = None,
        end_month: str | None = None,
        before_month: str | None = None,
    ) -> list[str]: ...


@runtime_checkable
class AssetRepositoryProtocol(TransactionalRepository, Protocol):
    def save_asset(self, asset: Asset) -> None: ...

    def get_asset_by_id(self, asset_id: int) -> Asset: ...

    def deactivate_asset(self, asset_id: int) -> bool: ...

    def save_asset_snapshot(self, snapshot: AssetSnapshot, *, commit: bool = True) -> None: ...

    def load_assets(self, *, active_only: bool = False) -> list[Asset]: ...

    def load_asset_snapshots(self, asset_id: int | None = None) -> list[AssetSnapshot]: ...

    def get_latest_asset_snapshots(self, *, active_only: bool = True) -> list[AssetSnapshot]: ...

    def replace_assets(self, assets: list[Asset], snapshots: list[AssetSnapshot]) -> None: ...


@runtime_checkable
class GoalRepositoryProtocol(TransactionalRepository, Protocol):
    def save_goal(self, goal: Goal) -> None: ...

    def get_goal_by_id(self, goal_id: int) -> Goal: ...

    def delete_goal(self, goal_id: int) -> bool: ...

    def load_goals(self) -> list[Goal]: ...

    def replace_goals(self, goals: list[Goal]) -> None: ...


@runtime_checkable
class BudgetRepositoryProtocol(Protocol):
    def create_budget(self, budget: NewBudget) -> int: ...

    def load_budgets(self) -> list[Budget]: ...

    def get_budget(self, budget_id: int) -> Budget | None: ...

    def delete_budget(self, budget_id: int) -> bool: ...

    def update_budget_limit(self, budget_id: int, limit_base: float, limit_minor: int) -> bool: ...

    def find_overlapping_budget(
        self,
        scope_type: str,
        scope_value: str,
        start_date: str,
        end_date: str,
        *,
        exclude_id: int | None = None,
    ) -> Budget | None: ...

    def replace_budgets(self, budgets: list[Budget]) -> None: ...

    def sum_amount_base_minor(
        self,
        record_types: tuple[str, ...],
        *,
        start_date: str | None = None,
        end_date: str | None = None,
        category: str | None = None,
        tag: str | None = None,
    ) -> int: ...


@runtime_checkable
class DebtRepositoryProtocol(TransactionalRepository, Protocol):
    def get_debt_by_id(self, debt_id: int) -> Debt: ...

    def load_debts(self) -> list[Debt]: ...

    def save_debt(self, debt: Debt) -> None: ...

    def save_debt_payment(self, payment: DebtPayment) -> None: ...

    def get_debt_payment_by_id(self, payment_id: int) -> DebtPayment: ...

    def load_debt_payments(self, debt_id: int | None = None) -> list[DebtPayment]: ...

    def delete_debt(self, debt_id: int) -> bool: ...

    def delete_debt_payment(self, payment_id: int) -> bool: ...

    def latest_debt_id(self) -> int | None: ...

    def latest_debt_payment_id(self) -> int | None: ...

    def latest_record_id(self) -> int | None: ...

    def save(self, record: Record) -> None: ...

    def load_all(self) -> list[Record]: ...

    def delete_by_index(self, index: int) -> bool: ...

    def load_wallets(self) -> list[Wallet]: ...


@runtime_checkable
class DistributionRepositoryProtocol(AnalyticsRepositoryProtocol, Protocol):
    def create_distribution_item(
        self, name: str, group_name: str, sort_order: int, pct: float, pct_minor: int
    ) -> int: ...

    def load_distribution_items(self, *, active_only: bool = True) -> list[DistributionItem]: ...

    def get_distribution_item(self, item_id: int) -> DistributionItem | None: ...

    def update_distribution_item(self, item_id: int, **fields: object) -> None: ...

    def delete_distribution_item(self, item_id: int) -> None: ...

    def create_distribution_subitem(
        self, item_id: int, name: str, sort_order: int, pct: float, pct_minor: int
    ) -> int: ...

    def load_distribution_subitems(
        self, item_id: int, *, active_only: bool = True
    ) -> list[DistributionSubitem]: ...

    def get_distribution_subitem(self, subitem_id: int) -> DistributionSubitem | None: ...

    def update_distribution_subitem(self, subitem_id: int, **fields: object) -> None: ...

    def delete_distribution_subitem(self, subitem_id: int) -> None: ...

    def sum_active_distribution_item_pct_minor(self) -> int: ...

    def sum_active_distribution_subitem_pct_minor(self, item_id: int) -> tuple[int, int]: ...

    def replace_distribution_structure(
        self,
        items: list[DistributionItem],
        subitems_by_item: dict[int, list[DistributionSubitem]],
    ) -> None: ...

    def get_distribution_snapshot_flags(self, month: str) -> tuple[bool, bool] | None: ...

    def save_distribution_snapshot(self, row: FrozenDistributionRow) -> None: ...

    def delete_distribution_snapshot(self, month: str) -> None: ...

    def load_distribution_snapshots(
        self,
        start_month: str | None = None,
        end_month: str | None = None,
    ) -> list[FrozenDistributionRow]: ...

    def replace_distribution_snapshots(self, rows: list[FrozenDistributionRow]) -> None: ...


@runtime_checkable
class AuditRepositoryProtocol(Protocol):
    @property
    def db_path(self) -> str: ...

    def foreign_key_issues(self) -> list[Any]: ...

    def has_system_wallet_row(self) -> bool: ...

    def load_audit_reference_data(self) -> AuditReferenceData: ...

    def iter_audit_record_rows(self) -> Iterator[dict[str, Any]]: ...

    def load_record_debt_links(self) -> dict[int, int]: ...

    def load_record_ids(self) -> set[int]: ...

    def load_all(self) -> list[Record]: ...

    def load_transfers(self) -> list[Transfer]: ...

    def load_wallets(self) -> list[Wallet]: ...

    def load_mandatory_expenses(self) -> list[MandatoryExpenseRecord]: ...

    def load_debts(self) -> list[Debt]: ...

    def load_debt_payments(self, debt_id: int | None = None) -> list[DebtPayment]: ...
