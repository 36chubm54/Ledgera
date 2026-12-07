from __future__ import annotations

from datetime import date as dt_date

from app.data.protocols import BudgetRepositoryProtocol
from app.data.query_models import EXPENSE_RECORD_TYPES, NewBudget
from domain.budget import Budget, BudgetResult, compute_pace_status
from domain.validation import parse_ymd
from services.planning.budget.helpers import forecast_budget
from utils.finance.money import minor_to_money, to_minor_units, to_money_float
from utils.records.tags import normalize_tag_name


class BudgetService:
    """Reads records and manages persisted budgets."""

    def __init__(self, repository: BudgetRepositoryProtocol) -> None:
        self._repo = repository

    def create_budget(
        self,
        category: str,
        start_date: str,
        end_date: str,
        limit_base: float,
        *,
        include_mandatory: bool = False,
        scope_type: str | None = None,
        scope_value: str = "",
    ) -> Budget:
        scope_type = str(scope_type or "category").strip().lower() or "category"
        if scope_type not in {"category", "tag"}:
            raise ValueError("scope_type must be 'category' or 'tag'")
        if scope_type == "category" and not str(category or "").strip():
            raise ValueError("Category is required")
        scope_value = str(scope_value or category or "").strip()
        if scope_type == "tag":
            scope_value = normalize_tag_name(scope_value)
        if not scope_value:
            raise ValueError("Scope value is required")
        category = scope_value if scope_type == "category" else str(category or scope_value).strip()

        start = parse_ymd(start_date)
        end = parse_ymd(end_date)
        if start > end:
            raise ValueError("start_date must be <= end_date")

        limit_value = to_money_float(limit_base)
        if limit_value <= 0:
            raise ValueError("Budget limit must be positive")

        start_text = start.isoformat()
        end_text = end.isoformat()
        self._check_overlap(scope_type, scope_value, start_text, end_text, exclude_id=None)

        budget_id = self._repo.create_budget(
            NewBudget(
                category=category,
                scope_type=scope_type,
                scope_value=scope_value,
                start_date=start_text,
                end_date=end_text,
                limit_base=limit_value,
                limit_base_minor=to_minor_units(limit_value),
                include_mandatory=bool(include_mandatory),
            )
        )
        return self._load_budget_by_id(budget_id)

    def get_budgets(self) -> list[Budget]:
        return self._repo.load_budgets()

    def delete_budget(self, budget_id: int) -> None:
        if not self._repo.delete_budget(int(budget_id)):
            raise ValueError(f"Budget not found: {budget_id}")

    def update_budget_limit(self, budget_id: int, new_limit_base: float) -> Budget:
        limit_value = to_money_float(new_limit_base)
        if limit_value <= 0:
            raise ValueError("Budget limit must be positive")
        if not self._repo.update_budget_limit(
            int(budget_id), limit_value, to_minor_units(limit_value)
        ):
            raise ValueError(f"Budget not found: {budget_id}")
        return self._load_budget_by_id(int(budget_id))

    def replace_budgets(self, budgets: list[Budget]) -> None:
        self._repo.replace_budgets(list(budgets))

    def get_budget_result(self, budget: Budget, today: dt_date | None = None) -> BudgetResult:
        today = today or dt_date.today()
        spent_minor = self._spent_minor(budget)
        spent_base = minor_to_money(spent_minor)
        limit_minor = budget.limit_base_minor
        usage_pct = round(spent_minor / limit_minor * 100.0, 1) if limit_minor > 0 else 0.0
        time_pct = budget.time_pct(today)
        (
            forecast_remaining_base,
            forecast_delta_base,
            forecast_days_left,
            forecast_status_key,
            forecast_status_params,
        ) = forecast_budget(budget, spent_minor=spent_minor, today=today)
        return BudgetResult(
            budget=budget,
            spent_base=spent_base,
            spent_minor=spent_minor,
            status=budget.status(today),
            pace_status=compute_pace_status(spent_minor, limit_minor, usage_pct, time_pct),
            usage_pct=usage_pct,
            time_pct=time_pct,
            remaining_base=to_money_float(budget.limit_base - spent_base),
            forecast_remaining_base=forecast_remaining_base,
            forecast_delta_base=forecast_delta_base,
            forecast_days_left=forecast_days_left,
            forecast_status_key=forecast_status_key,
            forecast_status_params=forecast_status_params,
        )

    def get_all_results(self, today: dt_date | None = None) -> list[BudgetResult]:
        today = today or dt_date.today()
        budgets = self.get_budgets()
        if not budgets:
            return []

        spent_minor_by_budget: dict[int, int] = {budget.id: 0 for budget in budgets}
        for budget in budgets:
            spent_minor_by_budget[int(budget.id)] = self._spent_minor(budget)

        results: list[BudgetResult] = []
        for budget in budgets:
            spent_minor = int(spent_minor_by_budget.get(budget.id, 0))
            spent_base = minor_to_money(spent_minor)
            limit_minor = budget.limit_base_minor
            usage_pct = round(spent_minor / limit_minor * 100.0, 1) if limit_minor > 0 else 0.0
            time_pct = budget.time_pct(today)
            (
                forecast_remaining_base,
                forecast_delta_base,
                forecast_days_left,
                forecast_status_key,
                forecast_status_params,
            ) = forecast_budget(budget, spent_minor=spent_minor, today=today)
            results.append(
                BudgetResult(
                    budget=budget,
                    spent_base=spent_base,
                    spent_minor=spent_minor,
                    status=budget.status(today),
                    pace_status=compute_pace_status(spent_minor, limit_minor, usage_pct, time_pct),
                    usage_pct=usage_pct,
                    time_pct=time_pct,
                    remaining_base=to_money_float(budget.limit_base - spent_base),
                    forecast_remaining_base=forecast_remaining_base,
                    forecast_delta_base=forecast_delta_base,
                    forecast_days_left=forecast_days_left,
                    forecast_status_key=forecast_status_key,
                    forecast_status_params=forecast_status_params,
                )
            )
        return results

    def _spent_minor(self, budget: Budget) -> int:
        record_types = EXPENSE_RECORD_TYPES if budget.include_mandatory else ("expense",)
        if budget.scope_type == "tag":
            return self._repo.sum_amount_base_minor(
                record_types,
                start_date=budget.start_date,
                end_date=budget.end_date,
                tag=budget.scope_value,
            )
        return self._repo.sum_amount_base_minor(
            record_types,
            start_date=budget.start_date,
            end_date=budget.end_date,
            category=budget.scope_value,
        )

    def _check_overlap(
        self,
        scope_type: str,
        scope_value: str,
        start_date: str,
        end_date: str,
        exclude_id: int | None,
    ) -> None:
        existing = self._repo.find_overlapping_budget(
            scope_type, scope_value, start_date, end_date, exclude_id=exclude_id
        )
        if existing is not None:
            raise ValueError(
                f"Budget for '{scope_value}' already exists for overlapping period {existing.start_date} - {existing.end_date}"  # noqa: E501
            )

    def _load_budget_by_id(self, budget_id: int) -> Budget:
        budget = self._repo.get_budget(int(budget_id))
        if budget is None:
            raise ValueError(f"Budget not found: {budget_id}")
        return budget
