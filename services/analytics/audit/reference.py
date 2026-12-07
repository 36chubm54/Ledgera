from __future__ import annotations

from dataclasses import dataclass
from typing import Any

from app.data.protocols import AuditRepositoryProtocol


@dataclass(frozen=True)
class AuditReferenceRows:
    wallet_rows: list[dict[str, Any]]
    transfer_rows: list[dict[str, Any]]
    mandatory_expense_rows: list[dict[str, Any]]
    debt_rows: list[dict[str, Any]]
    debt_payment_rows: list[dict[str, Any]]
    tag_rows: list[dict[str, Any]]
    record_tag_rows: list[dict[str, Any]]
    asset_rows: list[dict[str, Any]]
    asset_snapshot_rows: list[dict[str, Any]]
    goal_rows: list[dict[str, Any]]


def load_audit_reference_rows(repo: AuditRepositoryProtocol) -> AuditReferenceRows:
    data = repo.load_audit_reference_data()
    return AuditReferenceRows(
        wallet_rows=list(data.wallet_rows),
        transfer_rows=list(data.transfer_rows),
        mandatory_expense_rows=list(data.mandatory_expense_rows),
        debt_rows=list(data.debt_rows),
        debt_payment_rows=list(data.debt_payment_rows),
        tag_rows=list(data.tag_rows),
        record_tag_rows=list(data.record_tag_rows),
        asset_rows=list(data.asset_rows),
        asset_snapshot_rows=list(data.asset_snapshot_rows),
        goal_rows=list(data.goal_rows),
    )
