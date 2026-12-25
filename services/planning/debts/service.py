from __future__ import annotations

import logging
from dataclasses import replace
from typing import Any, cast

from app.data.protocols import DebtRepositoryProtocol
from app.use_cases_pkg.support import wallet_balance_base, wallet_by_id
from bridge.ledgera_bridge import RustDebtCore, get_debt_core
from domain.debt import Debt, DebtKind, DebtOperationType, DebtPayment, DebtStatus
from domain.records import ExpenseRecord, IncomeRecord, Record
from services.planning.debts.helpers import (
    apply_payment_to_debt,
    normalize_date,
    validate_payment_amount,
)
from utils.finance.money import (
    minor_to_money,
    rate_to_text,
    to_minor_units,
    to_money_float,
    to_rate_float,
)

_RUST_DEBT_CORE = get_debt_core()
logger = logging.getLogger(__name__)


def _payload_int(payload: dict[str, object], key: str, default: int = 0) -> int:
    return int(cast(Any, payload.get(key, default)))


def _payload_float(payload: dict[str, object], key: str, default: float = 0.0) -> float:
    return float(cast(Any, payload.get(key, default)))


def _payload_str(payload: dict[str, object], key: str, default: str = "") -> str:
    return str(payload.get(key, default))


class DebtService:
    def __init__(self, repository: DebtRepositoryProtocol) -> None:
        self._repo = repository

    def _rust_core(self, operation: str) -> tuple[RustDebtCore | None, str | None]:
        db_path = self._db_path()
        if _RUST_DEBT_CORE is not None and db_path:
            logger.debug("debt_rust_path operation=%s", operation)
            return cast(RustDebtCore, _RUST_DEBT_CORE), db_path
        reason = "rust_core_unavailable" if _RUST_DEBT_CORE is None else "db_path_missing"
        logger.debug("debt_python_fallback operation=%s reason=%s", operation, reason)
        return None, None

    def _log_rust_read_fallback(self, operation: str, exc: Exception) -> None:
        logger.warning(
            "debt_rust_read_fallback operation=%s exception_type=%s",
            operation,
            exc.__class__.__name__,
        )

    def _log_rust_mutation_failed(self, operation: str, exc: Exception) -> None:
        logger.warning(
            "debt_rust_mutation_failed operation=%s exception_type=%s",
            operation,
            exc.__class__.__name__,
        )

    def create_debt(
        self,
        *,
        contact_name: str,
        wallet_id: int,
        amount_base: float,
        created_at: str,
        currency: str = "KZT",
        interest_rate: float = 0.0,
        description: str = "",
    ) -> Debt:
        return self._create_obligation(
            kind=DebtKind.DEBT,
            contact_name=contact_name,
            wallet_id=wallet_id,
            amount_base=amount_base,
            created_at=created_at,
            currency=currency,
            interest_rate=interest_rate,
            description=description,
        )

    def create_loan(
        self,
        *,
        contact_name: str,
        wallet_id: int,
        amount_base: float,
        created_at: str,
        currency: str = "KZT",
        interest_rate: float = 0.0,
        description: str = "",
    ) -> Debt:
        return self._create_obligation(
            kind=DebtKind.LOAN,
            contact_name=contact_name,
            wallet_id=wallet_id,
            amount_base=amount_base,
            created_at=created_at,
            currency=currency,
            interest_rate=interest_rate,
            description=description,
        )

    def register_payment(
        self,
        *,
        debt_id: int,
        wallet_id: int,
        amount_base: float,
        payment_date: str,
        description: str = "",
    ) -> DebtPayment:
        debt = self._repo.get_debt_by_id(int(debt_id))
        payment_amount_minor = self._validate_payment_amount(debt, amount_base)
        payment_date_text = normalize_date(payment_date)
        record = self._build_payment_record(
            debt=debt,
            wallet_id=wallet_id,
            amount_minor=payment_amount_minor,
            payment_date=payment_date_text,
            description=description,
        )
        payment = DebtPayment(
            id=self._next_debt_payment_id(),
            debt_id=int(debt.id),
            record_id=None,
            operation_type=(
                DebtOperationType.DEBT_REPAY
                if debt.kind is DebtKind.DEBT
                else DebtOperationType.LOAN_COLLECT
            ),
            principal_paid_minor=payment_amount_minor,
            is_write_off=False,
            payment_date=payment_date_text,
        )

        rust_core, db_path = self._rust_core("register_payment")
        if rust_core is not None and db_path:
            try:
                return self._payment_from_payload(
                    rust_core.debt_register_payment(
                        db_path,
                        int(debt.id),
                        self._payment_to_payload(payment),
                        self._record_payload_from_record(record),
                    )
                )
            except Exception as exc:
                self._log_rust_mutation_failed("register_payment", exc)
                raise

        with self._repo.transaction():
            self._repo.save(record)
            record_id = self._latest_record_id()
            payment = replace(payment, record_id=record_id)
            self._repo.save_debt_payment(payment)
            self._repo.save_debt(
                apply_payment_to_debt(
                    debt,
                    payment_minor=payment_amount_minor,
                    closed_at=payment_date_text,
                )
            )
            return self._repo.get_debt_payment_by_id(self._latest_debt_payment_id())

    def register_write_off(
        self,
        *,
        debt_id: int,
        amount_base: float,
        payment_date: str,
    ) -> DebtPayment:
        debt = self._repo.get_debt_by_id(int(debt_id))
        payment_amount_minor = self._validate_payment_amount(debt, amount_base)
        payment_date_text = normalize_date(payment_date)
        payment = DebtPayment(
            id=self._next_debt_payment_id(),
            debt_id=int(debt.id),
            record_id=None,
            operation_type=DebtOperationType.DEBT_FORGIVE,
            principal_paid_minor=payment_amount_minor,
            is_write_off=True,
            payment_date=payment_date_text,
        )

        rust_core, db_path = self._rust_core("register_write_off")
        if rust_core is not None and db_path:
            try:
                return self._payment_from_payload(
                    rust_core.debt_register_payment(
                        db_path,
                        int(debt.id),
                        self._payment_to_payload(payment),
                        None,
                    )
                )
            except Exception as exc:
                self._log_rust_mutation_failed("register_write_off", exc)
                raise

        with self._repo.transaction():
            self._repo.save_debt_payment(payment)
            self._repo.save_debt(
                apply_payment_to_debt(
                    debt,
                    payment_minor=payment_amount_minor,
                    closed_at=payment_date_text,
                )
            )
            return self._repo.get_debt_payment_by_id(self._latest_debt_payment_id())

    def close_debt(
        self,
        *,
        debt_id: int,
        payment_date: str,
        wallet_id: int | None = None,
        write_off: bool = False,
        description: str = "",
    ) -> Debt:
        debt = self._repo.get_debt_by_id(int(debt_id))
        remaining_base = minor_to_money(debt.remaining_amount_minor)
        if debt.remaining_amount_minor <= 0:
            return debt
        if write_off:
            self.register_write_off(
                debt_id=debt.id,
                amount_base=remaining_base,
                payment_date=payment_date,
            )
        else:
            if wallet_id is None:
                raise ValueError("wallet_id is required for cash close")
            self.register_payment(
                debt_id=debt.id,
                wallet_id=wallet_id,
                amount_base=remaining_base,
                payment_date=payment_date,
                description=description,
            )
        return self._repo.get_debt_by_id(int(debt_id))

    def delete_debt(self, debt_id: int) -> None:
        rust_core, db_path = self._rust_core("delete_debt")
        if rust_core is not None and db_path:
            try:
                rust_core.debt_delete(db_path, int(debt_id))
                return
            except Exception as exc:
                self._log_rust_mutation_failed("delete_debt", exc)
                raise
        if not self._repo.delete_debt(int(debt_id)):
            raise ValueError(f"Debt not found: {debt_id}")

    def delete_payment(self, payment_id: int, *, delete_linked_record: bool = False) -> None:
        rust_core, db_path = self._rust_core("delete_payment")
        if rust_core is not None and db_path:
            try:
                rust_core.debt_delete_payment(db_path, int(payment_id), bool(delete_linked_record))
                return
            except Exception as exc:
                self._log_rust_mutation_failed("delete_payment", exc)
                raise
        payment = self._repo.get_debt_payment_by_id(int(payment_id))
        debt = self._repo.get_debt_by_id(int(payment.debt_id))
        restored_remaining = min(
            int(debt.total_amount_minor),
            int(debt.remaining_amount_minor) + int(payment.principal_paid_minor),
        )
        reopened = replace(
            debt,
            remaining_amount_minor=restored_remaining,
            status=DebtStatus.OPEN if restored_remaining > 0 else debt.status,
            closed_at=None if restored_remaining > 0 else debt.closed_at,
        )

        with self._repo.transaction():
            # Delete the linked cashflow record first, before any repo-level
            # ID renormalization triggered by debt-payment deletion can make
            # the stored record_id stale.
            if delete_linked_record and payment.record_id is not None:
                self._delete_record_by_id(int(payment.record_id))
            if not self._repo.delete_debt_payment(int(payment_id)):
                raise ValueError(f"Debt payment not found: {payment_id}")
            self._repo.save_debt(reopened)

    def recalculate_debt(self, debt_id: int) -> Debt:
        debt = self._repo.get_debt_by_id(int(debt_id))
        rust_core, db_path = self._rust_core("recalculate_debt")
        if rust_core is not None and db_path:
            try:
                payload = rust_core.debt_recalculate_payload(db_path, int(debt_id))
                recalculated = replace(
                    debt,
                    remaining_amount_minor=_payload_int(payload, "remaining_amount_minor"),
                    status=DebtStatus(str(payload.get("status", DebtStatus.OPEN.value))),
                    closed_at=(
                        None if payload.get("closed_at") is None else str(payload.get("closed_at"))
                    ),
                )
                self._repo.save_debt(recalculated)
                return self._repo.get_debt_by_id(int(debt_id))
            except Exception as exc:
                self._log_rust_read_fallback("recalculate_debt", exc)

        payments = self._repo.load_debt_payments(int(debt_id))
        paid_minor = sum(int(payment.principal_paid_minor) for payment in payments)
        remaining_minor = max(0, int(debt.total_amount_minor) - paid_minor)
        latest_payment_date = payments[-1].payment_date if payments else None
        recalculated = replace(
            debt,
            remaining_amount_minor=remaining_minor,
            status=DebtStatus.CLOSED if remaining_minor == 0 else DebtStatus.OPEN,
            closed_at=latest_payment_date if remaining_minor == 0 else None,
        )
        self._repo.save_debt(recalculated)
        return self._repo.get_debt_by_id(int(debt_id))

    def get_debt_history(self, debt_id: int) -> list[DebtPayment]:
        rust_core, db_path = self._rust_core("get_debt_history")
        if rust_core is not None and db_path:
            try:
                return [
                    self._payment_from_payload(row)
                    for row in rust_core.debt_payment_rows(db_path, int(debt_id))
                ]
            except Exception as exc:
                self._log_rust_read_fallback("get_debt_history", exc)
        return self._repo.load_debt_payments(int(debt_id))

    def get_all_debts(self) -> list[Debt]:
        rust_core, db_path = self._rust_core("get_all_debts")
        if rust_core is not None and db_path:
            try:
                return [self._debt_from_payload(row) for row in rust_core.debt_rows(db_path)]
            except Exception as exc:
                self._log_rust_read_fallback("get_all_debts", exc)
        return self._repo.load_debts()

    def get_open_debts(self) -> list[Debt]:
        return [debt for debt in self.get_all_debts() if debt.status is DebtStatus.OPEN]

    def get_closed_debts(self) -> list[Debt]:
        return [debt for debt in self.get_all_debts() if debt.status is DebtStatus.CLOSED]

    def _create_obligation(
        self,
        *,
        kind: DebtKind,
        contact_name: str,
        wallet_id: int,
        amount_base: float,
        created_at: str,
        currency: str,
        interest_rate: float,
        description: str,
    ) -> Debt:
        created_at_text = normalize_date(created_at)
        contact = str(contact_name or "").strip()
        if not contact:
            raise ValueError("Contact name is required")
        amount_minor = to_minor_units(amount_base)
        if amount_minor <= 0:
            raise ValueError("Amount must be positive")

        wallet = wallet_by_id(self._repo, int(wallet_id))
        if not wallet.is_active:
            raise ValueError("Cannot create obligation for inactive wallet")
        if kind is DebtKind.LOAN:
            self._assert_wallet_can_spend(wallet_id, amount_base)

        debt = Debt(
            id=self._next_debt_id(),
            contact_name=contact,
            kind=kind,
            total_amount_minor=amount_minor,
            remaining_amount_minor=amount_minor,
            currency=str(currency or "KZT").upper(),
            interest_rate=float(interest_rate),
            status=DebtStatus.OPEN,
            created_at=created_at_text,
        )

        rust_core, db_path = self._rust_core(f"create_{kind.value}")
        if rust_core is not None and db_path:
            try:
                record = self._build_open_record(
                    debt=debt,
                    wallet_id=wallet_id,
                    amount_minor=amount_minor,
                    operation_date=created_at_text,
                    description=description,
                )
                return self._debt_from_payload(
                    rust_core.debt_create_obligation(
                        db_path,
                        self._debt_to_payload(debt),
                        self._record_payload_from_record(record),
                    )
                )
            except Exception as exc:
                self._log_rust_mutation_failed(f"create_{kind.value}", exc)
                raise

        with self._repo.transaction():
            self._repo.save_debt(debt)
            persisted_debt = self._repo.get_debt_by_id(self._latest_debt_id())
            record = self._build_open_record(
                debt=persisted_debt,
                wallet_id=wallet_id,
                amount_minor=amount_minor,
                operation_date=created_at_text,
                description=description,
            )
            self._repo.save(record)
            return persisted_debt

    def _build_open_record(
        self,
        *,
        debt: Debt,
        wallet_id: int,
        amount_minor: int,
        operation_date: str,
        description: str,
    ) -> Record:
        amount_base = minor_to_money(amount_minor)
        common = {
            "date": operation_date,
            "wallet_id": int(wallet_id),
            "related_debt_id": int(debt.id),
            "amount_original": amount_base,
            "currency": str(debt.currency).upper(),
            "rate_at_operation": 1.0,
            "amount_base": amount_base,
            "category": "Debt" if debt.kind is DebtKind.DEBT else "Loan",
            "description": str(description or debt.contact_name),
        }
        if debt.kind is DebtKind.DEBT:
            return IncomeRecord(**common)
        return ExpenseRecord(**common)

    def _build_payment_record(
        self,
        *,
        debt: Debt,
        wallet_id: int,
        amount_minor: int,
        payment_date: str,
        description: str,
    ) -> Record:
        amount_base = minor_to_money(amount_minor)
        common = {
            "date": payment_date,
            "wallet_id": int(wallet_id),
            "related_debt_id": int(debt.id),
            "amount_original": amount_base,
            "currency": str(debt.currency).upper(),
            "rate_at_operation": 1.0,
            "amount_base": amount_base,
            "category": "Debt payment" if debt.kind is DebtKind.DEBT else "Loan payment",
            "description": str(description or debt.contact_name),
        }
        if debt.kind is DebtKind.DEBT:
            self._assert_wallet_can_spend(wallet_id, amount_base)
            return ExpenseRecord(**common)
        return IncomeRecord(**common)

    def _assert_wallet_can_spend(self, wallet_id: int, amount_base: float) -> None:
        wallet = wallet_by_id(self._repo, int(wallet_id))
        if wallet.allow_negative:
            return
        balance = wallet_balance_base(wallet, self._repo.load_all())
        projected_balance = to_money_float(balance - to_money_float(amount_base))
        if projected_balance < 0:
            raise ValueError("Insufficient funds in wallet")

    def _db_path(self) -> str | None:
        db_path = getattr(self._repo, "db_path", None)
        return db_path if isinstance(db_path, str) and db_path else None

    def _debt_from_payload(self, payload: dict[str, object]) -> Debt:
        return Debt(
            id=_payload_int(payload, "id"),
            contact_name=_payload_str(payload, "contact_name"),
            kind=DebtKind(_payload_str(payload, "kind")),
            total_amount_minor=_payload_int(payload, "total_amount_minor"),
            remaining_amount_minor=_payload_int(payload, "remaining_amount_minor"),
            currency=_payload_str(payload, "currency"),
            interest_rate=_payload_float(payload, "interest_rate"),
            status=DebtStatus(_payload_str(payload, "status")),
            created_at=_payload_str(payload, "created_at"),
            closed_at=(
                None if payload.get("closed_at") is None else _payload_str(payload, "closed_at")
            ),
        )

    def _payment_from_payload(self, payload: dict[str, object]) -> DebtPayment:
        return DebtPayment(
            id=_payload_int(payload, "id"),
            debt_id=_payload_int(payload, "debt_id"),
            record_id=(
                None if payload.get("record_id") is None else _payload_int(payload, "record_id")
            ),
            operation_type=DebtOperationType(_payload_str(payload, "operation_type")),
            principal_paid_minor=_payload_int(payload, "principal_paid_minor"),
            is_write_off=bool(payload.get("is_write_off", False)),
            payment_date=_payload_str(payload, "payment_date"),
        )

    def _debt_to_payload(self, debt: Debt) -> dict[str, object]:
        return {
            "id": int(debt.id),
            "contact_name": str(debt.contact_name),
            "kind": str(debt.kind.value),
            "total_amount_minor": int(debt.total_amount_minor),
            "remaining_amount_minor": int(debt.remaining_amount_minor),
            "currency": str(debt.currency).upper(),
            "interest_rate": float(debt.interest_rate),
            "status": str(debt.status.value),
            "created_at": str(debt.created_at),
            "closed_at": debt.closed_at,
        }

    def _payment_to_payload(self, payment: DebtPayment) -> dict[str, object]:
        return {
            "id": int(payment.id),
            "debt_id": int(payment.debt_id),
            "record_id": payment.record_id,
            "operation_type": str(payment.operation_type.value),
            "principal_paid_minor": int(payment.principal_paid_minor),
            "is_write_off": bool(payment.is_write_off),
            "payment_date": str(payment.payment_date),
        }

    def _record_payload_from_record(self, record: Record) -> dict[str, object]:
        return {
            "type": str(record.type),
            "date": str(record.date),
            "wallet_id": int(record.wallet_id),
            "amount_original": to_money_float(record.amount_original or 0.0),
            "amount_original_minor": to_minor_units(record.amount_original or 0.0),
            "currency": str(record.currency).upper(),
            "rate_at_operation": to_rate_float(record.rate_at_operation),
            "rate_at_operation_text": rate_to_text(record.rate_at_operation),
            "amount_base": to_money_float(record.amount_base or 0.0),
            "amount_base_minor": to_minor_units(record.amount_base or 0.0),
            "category": str(record.category),
            "note": str(record.description or ""),
            "period": getattr(record, "period", None),
        }

    def _validate_payment_amount(self, debt: Debt, amount_base: float) -> int:
        amount_minor = to_minor_units(amount_base)
        if _RUST_DEBT_CORE is not None:
            try:
                logger.debug("debt_rust_path operation=validate_payment_amount")
                rust_core = cast(RustDebtCore, _RUST_DEBT_CORE)
                return int(
                    rust_core.debt_validate_payment_amount(
                        int(debt.remaining_amount_minor),
                        amount_minor,
                    )
                )
            except Exception as exc:
                if exc.__class__.__name__ == "ValueError":
                    raise
                self._log_rust_read_fallback("validate_payment_amount", exc)
        else:
            logger.debug(
                "debt_python_fallback operation=validate_payment_amount reason=rust_core_unavailable" # noqa: E501
            )
        return validate_payment_amount(debt, amount_base)

    def _latest_debt_id(self) -> int:
        row = self._repo.query_one("SELECT id FROM debts ORDER BY id DESC LIMIT 1")
        if row is None:
            raise RuntimeError("Failed to retrieve inserted debt id")
        return int(row[0])

    def _latest_record_id(self) -> int:
        row = self._repo.query_one("SELECT id FROM records ORDER BY id DESC LIMIT 1")
        if row is None:
            raise RuntimeError("Failed to retrieve inserted record id")
        return int(row[0])

    def _latest_debt_payment_id(self) -> int:
        row = self._repo.query_one("SELECT id FROM debt_payments ORDER BY id DESC LIMIT 1")
        if row is None:
            raise RuntimeError("Failed to retrieve inserted debt payment id")
        return int(row[0])

    def _next_debt_id(self) -> int:
        debts = self._repo.load_debts()
        return max((int(debt.id) for debt in debts), default=0) + 1

    def _next_debt_payment_id(self) -> int:
        payments = self._repo.load_debt_payments()
        return max((int(payment.id) for payment in payments), default=0) + 1

    def _delete_record_by_id(self, record_id: int) -> None:
        records = self._repo.load_all()
        for index, record in enumerate(records):
            if int(record.id) == int(record_id):
                self._repo.delete_by_index(index)
                return
        raise ValueError(f"Record not found: {record_id}")
