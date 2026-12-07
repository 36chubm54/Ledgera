from __future__ import annotations

from pathlib import Path

from app.data.protocols import (
    AnalyticsRepositoryProtocol,
    AssetRepositoryProtocol,
    AuditRepositoryProtocol,
    BudgetRepositoryProtocol,
    DebtRepositoryProtocol,
    DistributionRepositoryProtocol,
    GoalRepositoryProtocol,
)
from infrastructure.sqlite_repository import SQLiteRecordRepository


class _SqlOnlyRepository:
    def query_all(self, sql: str, params: tuple = ()) -> list[object]:
        del sql, params
        return []

    def query_one(self, sql: str, params: tuple = ()) -> object | None:
        del sql, params
        return None

    def query_iter(
        self,
        sql: str,
        params: tuple = (),
        *,
        chunk_size: int = 1000,
    ):
        del sql, params, chunk_size
        yield from ()

    def execute(self, sql: str, params: tuple = ()) -> None:
        del sql, params

    def commit(self) -> None:
        return None

    def transaction(self):
        class _Tx:
            def __enter__(self):
                return self

            def __exit__(self, exc_type, exc, tb) -> bool:
                del exc_type, exc, tb
                return False

        return _Tx()

    def set_sqlite_sequence(self, table: str, seq: int | None = None) -> None:
        del table, seq


def test_raw_sql_access_does_not_satisfy_business_repository_protocols() -> None:
    repo = _SqlOnlyRepository()
    for protocol in (
        AnalyticsRepositoryProtocol,
        BudgetRepositoryProtocol,
        DistributionRepositoryProtocol,
        DebtRepositoryProtocol,
        AssetRepositoryProtocol,
        GoalRepositoryProtocol,
        AuditRepositoryProtocol,
    ):
        assert not isinstance(repo, protocol), protocol.__name__


def test_sqlite_repository_satisfies_business_repository_protocols(tmp_path: Path) -> None:
    repo = SQLiteRecordRepository(str(tmp_path / "protocols.db"))
    try:
        for protocol in (
            AnalyticsRepositoryProtocol,
            BudgetRepositoryProtocol,
            DistributionRepositoryProtocol,
            DebtRepositoryProtocol,
            AssetRepositoryProtocol,
            GoalRepositoryProtocol,
            AuditRepositoryProtocol,
        ):
            assert isinstance(repo, protocol), protocol.__name__
    finally:
        repo.close()
