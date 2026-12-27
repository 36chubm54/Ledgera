//! Which records stand behind a list or a figure. The journal, Analytics and Budget build
//! their SQL conditions here, so a figure and the list it opens cannot drift apart.

use rusqlite::types::Value;

use crate::record_links::is_payment_of;

/// Conditions joined with "and"; an unset or empty one does not narrow anything.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RecordFilterPayload {
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    pub wallet_id: Option<i64>,
    /// `expense` covers mandatory payments too, as Analytics counts them.
    pub record_type: Option<String>,
    pub category: Option<String>,
    pub tag: Option<String>,
    /// Budgets match a tag whatever its ASCII case; everything else matches it exactly.
    pub tag_any_case: bool,
    pub without_transfers: bool,
    /// Also leaves out records of the old service category "Transfer" that have no transfer.
    /// Analytics does not count them, Budget does.
    pub without_transfer_category: bool,
    pub without_mandatory: bool,
    /// Only payments booked from the template this decision belongs to, see [`crate::record_links`].
    pub template_decision_id: Option<i64>,
}

fn given(value: &Option<String>) -> Option<String> {
    value.as_ref().filter(|value| !value.is_empty()).cloned()
}

impl RecordFilterPayload {
    /// A condition for `WHERE` over the records table called `alias` (`"r."`, or `""`), with
    /// the values for its numbered placeholders `?1`, `?2` and so on.
    pub(crate) fn predicate(&self, alias: &str) -> (String, Vec<Value>) {
        // A subquery has columns of the same names, so the outer id is always qualified.
        let record_id = if alias.is_empty() { "records.id".to_owned() } else { format!("{alias}id") };
        let mut clauses: Vec<String> = Vec::new();
        let mut values: Vec<Value> = Vec::new();
        let mut bind = |value: Value| {
            values.push(value);
            format!("?{}", values.len())
        };
        if let Some(start_date) = given(&self.start_date) {
            clauses.push(format!("{alias}date >= {}", bind(Value::Text(start_date))));
        }
        if let Some(end_date) = given(&self.end_date) {
            clauses.push(format!("{alias}date <= {}", bind(Value::Text(end_date))));
        }
        if let Some(wallet_id) = self.wallet_id {
            clauses.push(format!("{alias}wallet_id = {}", bind(Value::Integer(wallet_id))));
        }
        match self.record_type.as_deref().map(str::trim).filter(|value| !value.is_empty()) {
            Some("expense") if self.without_mandatory => clauses.push(format!("{alias}type = 'expense'")),
            Some("expense") => clauses.push(format!("{alias}type IN ('expense', 'mandatory_expense')")),
            Some(record_type) => {
                clauses.push(format!("{alias}type = {}", bind(Value::Text(record_type.to_owned()))));
            }
            None if self.without_mandatory => clauses.push(format!("{alias}type <> 'mandatory_expense'")),
            None => {}
        }
        if let Some(category) = given(&self.category) {
            clauses.push(format!("{alias}category = {}", bind(Value::Text(category))));
        }
        if let Some(tag) = given(&self.tag) {
            let tag = bind(Value::Text(tag));
            let matches = if self.tag_any_case {
                format!("lower(filter_t.name) = lower({tag})")
            } else {
                format!("filter_t.name = {tag}")
            };
            clauses.push(has_tag(&record_id, &matches));
        }
        if self.without_transfers {
            clauses.push(format!("{alias}transfer_id IS NULL"));
        }
        if self.without_transfer_category {
            clauses.push(format!("{alias}category <> 'Transfer'"));
        }
        if let Some(decision_id) = self.template_decision_id {
            clauses.push(is_payment_of(&record_id, &bind(Value::Integer(decision_id))));
        }
        if clauses.is_empty() {
            clauses.push("1 = 1".to_owned());
        }
        (clauses.join(" AND "), values)
    }
}

/// The record `record_id` has a tag for which `matches` holds; the tag is `filter_t` there.
pub(crate) fn has_tag(record_id: &str, matches: &str) -> String {
    format!(
        "EXISTS (SELECT 1 FROM record_tags AS filter_rt \
         JOIN tags AS filter_t ON filter_t.id = filter_rt.tag_id \
         WHERE filter_rt.record_id = {record_id} AND {matches})"
    )
}

#[cfg(test)]
mod tests {
    use super::RecordFilterPayload;
    use crate::test_support::{remove_test_db, wallet_series_test_db};
    use crate::{
        analytics_generate, budget_create, budget_results, filtered_record_list_rows, record_totals,
        storage_clear_read_connection_cache, AnalyticsFilters, AnalyticsSnapshot, BudgetCreatePayload,
        RecordTotals,
    };
    use rusqlite::{params, Connection};

    /// Everything that makes a sum hard to repeat: transfers with a commission and the old
    /// category for them, mandatory payments, debts, a second currency, up to three tags that
    /// may differ only by case, more categories than the chart has slices, a leap February.
    fn mixed_ledger(name: &str, count: i64) -> String {
        let db_path = wallet_series_test_db(name);
        let mut conn = Connection::open(&db_path).unwrap();
        let tx = conn.transaction().unwrap();
        tx.execute_batch(
            "INSERT INTO wallets (id, name, currency, initial_balance, initial_balance_minor)
                 VALUES (101, 'Card', 'KZT', 0, 0), (102, 'Dollars', 'USD', 0, 0);
             INSERT INTO debts (id, contact_name, kind, total_amount_minor, remaining_amount_minor,
                                currency, status, created_at)
                 VALUES (1, 'Friend', 'debt', 10000, 5000, 'KZT', 'open', '2024-01-05');
             INSERT INTO tags (id, name) VALUES (1, 'food'), (2, 'Food'), (3, 'дом'), (4, 'trip');",
        )
        .unwrap();
        for id in 1..=count {
            // A fixed scatter: the same ledger on every run.
            let roll = (id * 7919 + id * id * 31) % 10_007;
            let transfer = roll % 10 == 0;
            let kind = match roll % 10 {
                1 | 2 => "income",
                3 | 4 => "mandatory_expense",
                _ => "expense",
            };
            let category = match roll % 16 {
                0 => "Transfer".to_owned(),
                1 => "Food".to_owned(),
                2 => "Commission".to_owned(),
                number => format!("Category {number}"),
            };
            let (wallet, currency, rate) = if roll % 3 == 0 { (102, "USD", 503) } else { (101, "KZT", 1) };
            let minor = 1 + roll * 13;
            let row = |id: i64, kind: &str, wallet: i64, transfer_id: Option<i64>, category: &str| {
                tx.execute(
                    "INSERT INTO records
                        (id, type, date, wallet_id, transfer_id, related_debt_id, amount_original,
                         amount_original_minor, currency, rate_at_operation, amount_base,
                         amount_base_minor, category)
                     VALUES (?1, ?2, date('2023-12-20', '+' || ?3 || ' days'), ?4, ?5, ?6, ?7, ?8, ?9,
                             ?10, ?11, ?12, ?13)",
                    params![
                        id,
                        kind,
                        roll % 800,
                        wallet,
                        transfer_id,
                        (roll % 17 == 0 && transfer_id.is_none()).then_some(1),
                        minor as f64 / 100.0,
                        minor,
                        currency,
                        rate,
                        (minor * rate) as f64 / 100.0,
                        minor * rate,
                        category
                    ],
                )
                .unwrap();
            };
            if transfer {
                tx.execute(
                    "INSERT INTO transfers (id, from_wallet_id, to_wallet_id, date, amount_original,
                                            currency, rate_at_operation, amount_base)
                     VALUES (?1, 101, 102, date('2023-12-20', '+' || ?2 || ' days'), 1, 'KZT', 1, 1)",
                    [id, roll % 800],
                )
                .unwrap();
                row(id, "expense", 101, Some(id), "Transfer");
                row(count + id, "income", 102, Some(id), "Transfer");
            } else {
                row(id, kind, wallet, None, &category);
            }
            for tag in 1..=4 {
                if (roll / tag) % 4 == 0 && roll % 5 != tag {
                    tx.execute("INSERT INTO record_tags (record_id, tag_id) VALUES (?1, ?2)", [id, tag])
                        .unwrap();
                }
            }
        }
        tx.commit().unwrap();
        db_path
    }

    fn analytics(db_path: &str, change: impl FnOnce(&mut AnalyticsFilters)) -> AnalyticsSnapshot {
        let mut filters = AnalyticsFilters {
            // Both ends cut a month.
            period_start: "2024-01-17".to_owned(),
            period_end: "2025-08-09".to_owned(),
            wallet_id: None,
            category: String::new(),
            tag: String::new(),
            tag_mode: "or".to_owned(),
            totals_mode: "fixed".to_owned(),
            group_by_category: false,
            breakdown_mode: "category".to_owned(),
            pie_period: "all_time".to_owned(),
            daily_month: "2024-02".to_owned(),
            monthly_year: "2024".to_owned(),
        };
        change(&mut filters);
        analytics_generate(db_path, &filters).unwrap()
    }

    fn listed(db_path: &str, filter: &RecordFilterPayload) -> RecordTotals {
        record_totals(&filtered_record_list_rows(db_path, filter).unwrap()).unwrap()
    }

    /// The figures of a snapshot: what each is, its amount, its count and its filter.
    type Figure = (String, i64, Option<i64>, Option<RecordFilterPayload>);

    fn figures(snapshot: &AnalyticsSnapshot) -> Vec<Figure> {
        let mut figures = Vec::new();
        for (list, rows) in [
            ("category", &snapshot.categories),
            ("group", &snapshot.grouped_categories),
            ("tag", &snapshot.tags),
            ("slice", &snapshot.infographic_categories),
        ] {
            for row in rows {
                if row.is_other {
                    assert_eq!(row.filter, None, "'Other' as a whole opens nothing");
                } else {
                    let name = format!("{list} {}", row.label);
                    figures.push((name, row.amount_base, Some(row.record_count), row.filter.clone()));
                }
                for detail in &row.details {
                    let name = format!("{list} other {}", detail.label);
                    figures.push((name, detail.amount_base, Some(detail.record_count), detail.filter.clone()));
                }
            }
        }
        for row in snapshot.monthly.iter().chain(&snapshot.infographic_monthly) {
            figures.push((format!("{} income", row.month), row.income_base, None, row.income_filter.clone()));
            figures.push((format!("{} expenses", row.month), row.expenses_base, None, row.expenses_filter.clone()));
            figures.push((format!("{} cashflow", row.month), row.cashflow_base, None, row.cashflow_filter.clone()));
        }
        for row in snapshot.daily.iter().chain(&snapshot.infographic_daily) {
            figures.push((format!("{} income", row.day), row.income_base, None, row.income_filter.clone()));
            figures.push((format!("{} expenses", row.day), row.expenses_base, None, row.expenses_filter.clone()));
        }
        figures
    }

    /// Every figure opens a list with exactly its sum, and only a zero opens none.
    fn assert_figures_open_their_records(db_path: &str, snapshot: &AnalyticsSnapshot) -> usize {
        let mut opened = 0;
        for (name, amount, count, filter) in figures(snapshot) {
            let Some(filter) = filter else {
                assert_eq!(amount, 0, "{name} has no filter");
                continue;
            };
            assert_ne!(amount, 0, "{name} is zero and still opens a list");
            let totals = listed(db_path, &filter);
            let sum = match filter.record_type.as_deref() {
                Some("income") => totals.income_base,
                Some("expense") => totals.expense_base,
                _ => totals.income_base - totals.expense_base,
            };
            assert_eq!(sum, amount, "{name}: {filter:?}");
            if let Some(count) = count {
                assert_eq!(totals.count, count, "{name}: {filter:?}");
            }
            opened += 1;
        }
        opened
    }

    #[test]
    fn every_analytics_figure_opens_the_records_it_adds_up() {
        let db_path = mixed_ledger("figures", 1_500);
        let snapshot = analytics(&db_path, |_| {});
        assert!(snapshot.grouped_categories.last().unwrap().is_other);
        assert_eq!(snapshot.infographic_daily.len(), 29);
        assert!(assert_figures_open_their_records(&db_path, &snapshot) > 200);
        // The chart for all time asks for no dates at all.
        let slice = snapshot.infographic_categories[0].filter.as_ref().unwrap();
        assert_eq!((&slice.start_date, &slice.end_date), (&None, &None));
        // A month cut by the period opens only the days inside it.
        let first = snapshot.monthly[0].expenses_filter.as_ref().unwrap();
        assert_eq!(first.start_date.as_deref(), Some("2024-01-17"));
        assert_eq!(first.end_date.as_deref(), Some("2024-01-31"));

        let narrowed = analytics(&db_path, |filters| {
            filters.wallet_id = Some(102);
            filters.category = "Category 5".to_owned();
            filters.pie_period = "2024-02".to_owned();
        });
        assert!(assert_figures_open_their_records(&db_path, &narrowed) > 10);
        storage_clear_read_connection_cache();
        remove_test_db(&db_path);
    }

    #[test]
    fn figures_the_journal_cannot_repeat_open_nothing() {
        let db_path = mixed_ledger("no_filter", 300);
        let mut conn = Connection::open(&db_path).unwrap();
        let tx = conn.transaction().unwrap();
        tx.execute(
            "INSERT INTO currency_rates (base_currency, currency, rate, rate_text, effective_date)
             VALUES ('KZT', 'USD', 600, '600', '2024-01-01')",
            [],
        )
        .unwrap();
        tx.commit().unwrap();
        let current = analytics(&db_path, |filters| filters.totals_mode = "current".to_owned());
        assert!(figures(&current).iter().any(|figure| figure.1 != 0));
        assert!(figures(&current).iter().all(|figure| figure.3.is_none()));

        // Under a filter by one tag, another tag's figure needs both.
        let tagged = analytics(&db_path, |filters| filters.tag = "дом".to_owned());
        for row in &tagged.tags {
            assert_eq!(row.filter.is_some(), row.label == "дом", "{}", row.label);
        }
        let several = analytics(&db_path, |filters| filters.tag = "дом, trip".to_owned());
        assert!(several.categories.iter().all(|row| row.filter.is_none()));
        assert!(!several.categories.is_empty());
        storage_clear_read_connection_cache();
        remove_test_db(&db_path);
    }

    #[test]
    fn every_budget_opens_the_records_it_counts_as_spent() {
        let db_path = mixed_ledger("budgets", 1_500);
        for (scope_type, scope_value) in [
            ("category", "Food"),
            ("category", "Transfer"),
            ("category", "Nothing"),
            ("tag", "food"),
            ("tag", "дом"),
        ] {
            for (include_mandatory, start_date, end_date) in
                [(true, "2024-02-01", "2024-02-29"), (false, "2024-03-10", "2031-12-31")]
            {
                budget_create(
                    &db_path,
                    BudgetCreatePayload {
                        category: scope_value,
                        scope_type,
                        scope_value,
                        start_date,
                        end_date,
                        limit_base: 100.0,
                        limit_base_minor: 10_000,
                        include_mandatory,
                    },
                )
                .unwrap();
            }
        }
        let results = budget_results(&db_path, Some("2025-06-15")).unwrap();
        assert_eq!(results.len(), 10);
        let mut opened = 0;
        for result in results {
            let Some(filter) = result.spent_filter else {
                assert_eq!(result.spent_minor, 0);
                continue;
            };
            assert_ne!(result.spent_minor, 0);
            assert_eq!(filter.without_mandatory, !result.budget.include_mandatory);
            assert_eq!(listed(&db_path, &filter).expense_base, result.spent_minor, "{filter:?}");
            opened += 1;
        }
        assert!(opened >= 6, "{opened}");
        // A budget by tag takes the tag in any case, the journal's own filter does not.
        let tag = |tag_any_case| RecordFilterPayload {
            tag: Some("FOOD".to_owned()),
            tag_any_case,
            ..RecordFilterPayload::default()
        };
        assert!(listed(&db_path, &tag(true)).count > 0);
        assert_eq!(listed(&db_path, &tag(false)).count, 0);
        storage_clear_read_connection_cache();
        remove_test_db(&db_path);
    }

    #[test]
    fn transfers_and_mandatory_payments_can_be_left_out_by_hand() {
        let db_path = mixed_ledger("by_hand", 300);
        let all = filtered_record_list_rows(&db_path, &RecordFilterPayload::default()).unwrap();
        let without_transfers = RecordFilterPayload {
            without_transfers: true,
            ..RecordFilterPayload::default()
        };
        let rows = filtered_record_list_rows(&db_path, &without_transfers).unwrap();
        assert!(rows.len() < all.len() && rows.iter().all(|row| row.transfer_id.is_none()));
        assert!(rows.iter().any(|row| row.category == "Transfer"));
        let strict = RecordFilterPayload {
            without_transfer_category: true,
            without_mandatory: true,
            ..without_transfers
        };
        let rows = filtered_record_list_rows(&db_path, &strict).unwrap();
        assert!(!rows.is_empty());
        assert!(rows.iter().all(|row| row.category != "Transfer" && row.record_type != "mandatory_expense"));
        assert!(rows.iter().any(|row| row.record_type == "income"));
        storage_clear_read_connection_cache();
        remove_test_db(&db_path);
    }

    /// Run by hand in a release build: `cargo test --release -p ledgera_engine_storage -- --ignored --nocapture measure_lists`.
    #[test]
    #[ignore]
    fn measure_lists_of_50_000_operations() {
        let db_path = mixed_ledger("speed", 50_000);
        let time = |name: &str, run: &dyn Fn() -> usize| {
            run();
            let started = std::time::Instant::now();
            let rows = run();
            println!("{name}: {rows} rows, {:?}", started.elapsed());
        };
        let list = |filter: &RecordFilterPayload| {
            let rows = filtered_record_list_rows(&db_path, filter).unwrap();
            record_totals(&rows).unwrap();
            rows.len()
        };
        let snapshot = analytics(&db_path, |_| {});
        time("analytics", &|| analytics(&db_path, |_| {}).categories.len());
        time("whole journal", &|| list(&RecordFilterPayload::default()));
        time("category", &|| list(snapshot.categories[0].filter.as_ref().unwrap()));
        time("tag", &|| list(snapshot.tags[0].filter.as_ref().unwrap()));
        time("month", &|| list(snapshot.monthly[3].cashflow_filter.as_ref().unwrap()));
        storage_clear_read_connection_cache();
        remove_test_db(&db_path);
    }
}
