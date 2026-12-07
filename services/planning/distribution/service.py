from __future__ import annotations

from datetime import date as dt_date

from app.data.protocols import DistributionRepositoryProtocol
from domain.distribution import (
    DistributionItem,
    DistributionSubitem,
    FrozenDistributionRow,
    ItemResult,
    MonthlyDistribution,
    SubitemResult,
    ValidationError,
)
from services.planning.distribution.helpers import (
    FULL_PCT_MINOR,
    apply_pct,
    cutoff_month,
    fmt_amount,
    month_bounds,
    normalize_name,
    normalize_pct,
)
from utils.finance.money import minor_to_money


class DistributionService:
    """Reads monthly net cashflow and manages persisted distribution structure."""

    def __init__(self, repository: DistributionRepositoryProtocol) -> None:
        self._repo = repository

    def create_item(
        self,
        name: str,
        *,
        group_name: str = "",
        sort_order: int = 0,
        pct: float = 0.0,
    ) -> DistributionItem:
        item_name = normalize_name(name, "Item name is required")
        pct_value, pct_minor = normalize_pct(pct)
        item_id = self._repo.create_distribution_item(
            item_name,
            str(group_name or "").strip(),
            int(sort_order),
            pct_value,
            pct_minor,
        )
        return self._load_item(item_id)

    def get_items(self, active_only: bool = True) -> list[DistributionItem]:
        return self._repo.load_distribution_items(active_only=active_only)

    def update_item_pct(self, item_id: int, new_pct: float) -> DistributionItem:
        self._assert_item_exists(item_id)
        pct_value, pct_minor = normalize_pct(new_pct)
        self._repo.update_distribution_item(int(item_id), pct=pct_value, pct_minor=pct_minor)
        return self._load_item(item_id)

    def update_item_name(self, item_id: int, new_name: str) -> DistributionItem:
        item_name = normalize_name(new_name, "Item name is required")
        self._assert_item_exists(item_id)
        self._repo.update_distribution_item(int(item_id), name=item_name)
        return self._load_item(item_id)

    def update_item_order(self, item_id: int, new_order: int) -> None:
        self._assert_item_exists(item_id)
        self._repo.update_distribution_item(int(item_id), sort_order=int(new_order))

    def delete_item(self, item_id: int) -> None:
        self._assert_item_exists(item_id)
        self._repo.delete_distribution_item(int(item_id))

    def create_subitem(
        self,
        item_id: int,
        name: str,
        *,
        sort_order: int = 0,
        pct: float = 0.0,
    ) -> DistributionSubitem:
        self._assert_item_exists(item_id)
        subitem_name = normalize_name(name, "Subitem name is required")
        pct_value, pct_minor = normalize_pct(pct)
        subitem_id = self._repo.create_distribution_subitem(
            int(item_id), subitem_name, int(sort_order), pct_value, pct_minor
        )
        return self._load_subitem(subitem_id)

    def get_subitems(self, item_id: int, active_only: bool = True) -> list[DistributionSubitem]:
        self._assert_item_exists(item_id)
        return self._repo.load_distribution_subitems(int(item_id), active_only=active_only)

    def export_structure(
        self,
    ) -> tuple[list[DistributionItem], dict[int, list[DistributionSubitem]]]:
        items = self.get_items(active_only=False)
        subitems_by_item = {
            int(item.id): self.get_subitems(item.id, active_only=False) for item in items
        }
        return items, subitems_by_item

    def replace_structure(
        self,
        items: list[DistributionItem],
        subitems_by_item: dict[int, list[DistributionSubitem]],
    ) -> None:
        self._repo.replace_distribution_structure(list(items), dict(subitems_by_item))

    def update_subitem_pct(self, subitem_id: int, new_pct: float) -> DistributionSubitem:
        self._assert_subitem_exists(subitem_id)
        pct_value, pct_minor = normalize_pct(new_pct)
        self._repo.update_distribution_subitem(int(subitem_id), pct=pct_value, pct_minor=pct_minor)
        return self._load_subitem(subitem_id)

    def update_subitem_name(self, subitem_id: int, new_name: str) -> DistributionSubitem:
        subitem_name = normalize_name(new_name, "Subitem name is required")
        self._assert_subitem_exists(subitem_id)
        self._repo.update_distribution_subitem(int(subitem_id), name=subitem_name)
        return self._load_subitem(subitem_id)

    def update_subitem_order(self, subitem_id: int, new_order: int) -> None:
        self._assert_subitem_exists(subitem_id)
        self._repo.update_distribution_subitem(int(subitem_id), sort_order=int(new_order))

    def delete_subitem(self, subitem_id: int) -> None:
        self._assert_subitem_exists(subitem_id)
        self._repo.delete_distribution_subitem(int(subitem_id))

    def validate(self) -> list[ValidationError]:
        errors: list[ValidationError] = []

        total_pct_minor = self._repo.sum_active_distribution_item_pct_minor()
        if total_pct_minor != FULL_PCT_MINOR:
            errors.append(
                ValidationError(
                    level="error",
                    message=(
                        f"Sum of top-level item percentages is "
                        f"{minor_to_money(total_pct_minor):.2f}% (must be 100.00%)"
                    ),
                )
            )

        for item in self.get_items(active_only=True):
            sub_total_minor, sub_count = self._repo.sum_active_distribution_subitem_pct_minor(
                int(item.id)
            )
            if sub_count == 0:
                continue
            if sub_total_minor != FULL_PCT_MINOR:
                errors.append(
                    ValidationError(
                        level="error",
                        message=(
                            f"Sum of subitem percentages for '{item.name}' is "
                            f"{minor_to_money(sub_total_minor):.2f}% (must be 100.00%)"
                        ),
                    )
                )

        return errors

    def get_net_income_for_month(self, month: str) -> tuple[float, int]:
        start_date, end_date = month_bounds(month)
        net_minor = self._repo.sum_signed_amount_base_minor(
            start_date=start_date,
            end_date=end_date,
            exclude_transfers=True,
        )
        return minor_to_money(net_minor), net_minor

    def get_monthly_distribution(self, month: str) -> MonthlyDistribution:
        net_income_base, net_income_minor = self.get_net_income_for_month(month)
        item_results: list[ItemResult] = []

        for item in self.get_items(active_only=True):
            item_minor = apply_pct(net_income_minor, item.pct_minor)
            subitem_results: list[SubitemResult] = []
            for subitem in self.get_subitems(item.id, active_only=True):
                sub_minor = apply_pct(item_minor, subitem.pct_minor)
                subitem_results.append(
                    SubitemResult(
                        subitem=subitem,
                        amount_base=minor_to_money(sub_minor),
                        amount_minor=sub_minor,
                    )
                )
            item_results.append(
                ItemResult(
                    item=item,
                    amount_base=minor_to_money(item_minor),
                    amount_minor=item_minor,
                    subitem_results=tuple(subitem_results),
                )
            )

        return MonthlyDistribution(
            month=month,
            net_income_base=net_income_base,
            net_income_minor=net_income_minor,
            item_results=tuple(item_results),
            is_negative=net_income_minor < 0,
        )

    def get_distribution_history(
        self,
        start_month: str,
        end_month: str,
    ) -> list[MonthlyDistribution]:
        month_bounds(start_month)
        month_bounds(end_month)
        if start_month > end_month:
            raise ValueError("start_month must be <= end_month")
        months = self._repo.load_record_months(start_month=start_month, end_month=end_month)
        return [self.get_monthly_distribution(month) for month in months]

    def get_available_months(self) -> list[str]:
        return self._repo.load_record_months()

    def is_month_fixed(self, month: str) -> bool:
        month_bounds(month)
        return self._repo.get_distribution_snapshot_flags(month) is not None

    def freeze_month(self, month: str, *, auto_fixed: bool = False) -> FrozenDistributionRow:
        distribution = self.get_monthly_distribution(month)
        items = self.get_items(active_only=True)
        column_order, headings_by_column = self._build_live_column_meta(items)
        values_by_column = self._distribution_row_values_map(distribution, items)
        values_by_column["month"] = month
        values_by_column["fixed"] = "Yes"
        frozen_row = FrozenDistributionRow(
            month=month,
            column_order=tuple(column_order),
            headings_by_column=dict(headings_by_column),
            values_by_column=dict(values_by_column),
            is_negative=distribution.is_negative,
            auto_fixed=bool(auto_fixed),
        )
        self._repo.save_distribution_snapshot(frozen_row)
        return frozen_row

    def freeze_closed_months(self, *, as_of: str | dt_date | None = None) -> list[str]:
        cutoff = cutoff_month(as_of)
        months = self._repo.load_record_months(before_month=cutoff)
        frozen_months: list[str] = []
        for month in months:
            if self.is_month_fixed(month):
                continue
            self.freeze_month(month, auto_fixed=True)
            frozen_months.append(month)
        return frozen_months

    def unfreeze_month(self, month: str) -> None:
        month_bounds(month)
        if self.is_month_auto_fixed(month):
            raise ValueError(f"Month {month} is auto-fixed and cannot be unfixed")
        self._repo.delete_distribution_snapshot(month)

    def toggle_month_fixed(self, month: str) -> bool:
        if self.is_month_fixed(month):
            self.unfreeze_month(month)
            return False
        self.freeze_month(month)
        return True

    def is_month_auto_fixed(self, month: str) -> bool:
        month_bounds(month)
        flags = self._repo.get_distribution_snapshot_flags(month)
        return flags is not None and flags[1]

    def get_frozen_rows(
        self,
        start_month: str | None = None,
        end_month: str | None = None,
    ) -> list[FrozenDistributionRow]:
        if start_month is not None:
            month_bounds(start_month)
        if end_month is not None:
            month_bounds(end_month)
        if start_month is not None and end_month is not None and start_month > end_month:
            raise ValueError("start_month must be <= end_month")
        return self._repo.load_distribution_snapshots(start_month, end_month)

    def replace_frozen_rows(self, rows: list[FrozenDistributionRow]) -> None:
        for frozen_row in rows:
            month_bounds(frozen_row.month)
        self._repo.replace_distribution_snapshots(list(rows))

    def _load_item(self, item_id: int) -> DistributionItem:
        item = self._repo.get_distribution_item(int(item_id))
        if item is None:
            raise ValueError(f"Distribution item not found: {item_id}")
        return item

    def _load_subitem(self, subitem_id: int) -> DistributionSubitem:
        subitem = self._repo.get_distribution_subitem(int(subitem_id))
        if subitem is None:
            raise ValueError(f"Distribution subitem not found: {subitem_id}")
        return subitem

    def _assert_item_exists(self, item_id: int) -> None:
        self._load_item(item_id)

    def _assert_subitem_exists(self, subitem_id: int) -> None:
        self._load_subitem(subitem_id)

    def _build_live_column_meta(
        self,
        items: list[DistributionItem],
    ) -> tuple[list[str], dict[str, str]]:
        column_ids = ["month", "fixed", "net_income"]
        headings = {
            "month": "Month",
            "fixed": "Fixed",
            "net_income": "Net income",
        }
        for item in items:
            item_key = f"item_{item.id}"
            column_ids.append(item_key)
            headings[item_key] = item.name
            for subitem in self.get_subitems(item.id):
                sub_key = f"sub_{subitem.id}"
                column_ids.append(sub_key)
                headings[sub_key] = f"  {subitem.name}"
        return column_ids, headings

    def _distribution_row_values_map(
        self,
        distribution: MonthlyDistribution,
        items: list[DistributionItem],
    ) -> dict[str, str]:
        item_results = {result.item.id: result for result in distribution.item_results}
        values = {
            "month": distribution.month,
            "fixed": "",
            "net_income": fmt_amount(distribution.net_income_base),
        }
        for item in items:
            result = item_results.get(item.id)
            item_key = f"item_{item.id}"
            if result is None:
                values[item_key] = "-"
                continue
            values[item_key] = fmt_amount(result.amount_base)
            sub_results = {sub.subitem.id: sub for sub in result.subitem_results}
            for subitem in self.get_subitems(item.id):
                sub_key = f"sub_{subitem.id}"
                sub_result = sub_results.get(subitem.id)
                values[sub_key] = "-" if sub_result is None else fmt_amount(sub_result.amount_base)
        return values
