//! What belongs together in the ledger: a record and its debt, a mandatory payment and its
//! template.
//!
//! The ends of a link are named by a **key**. Local ids are renumbered, so the key is the uuid.
//! A ledger that never synced has no uuids: there it is the id with a `#`, good for following
//! the link from rows just read. To keep one, see `id_moves`.

use std::collections::HashMap;

use rusqlite::{params_from_iter, Connection, OptionalExtension};

use crate::{
    sqlite_err, table_has_column, with_cached_read_connection, RecordFilterPayload, StorageResult,
};

/// The condition that `record` was booked from the template that the decision `decision`
/// belongs to. Decisions keep their ids when templates are renumbered, in every ledger.
pub(crate) fn is_payment_of(record: &str, decision: &str) -> String {
    format!(
        "{record} IN (SELECT link_d.record_id FROM mandatory_decisions AS link_d \
         WHERE link_d.template_id = \
             (SELECT link_o.template_id FROM mandatory_decisions AS link_o WHERE link_o.id = {decision}))"
    )
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RecordLinks {
    pub key: String,
    /// The debt or loan the record belongs to.
    pub debt_key: Option<String>,
    /// The template of a mandatory payment. Known only for payments booked from the list of
    /// auto-payments or added from the template by hand, where a decision keeps both, and
    /// for earlier ones that only one template can have made (`link_earlier_payments`).
    pub template_key: Option<String>,
}

/// SQL for the key of a row of `table` called `alias`; NULL when there is no row.
fn key_sql(conn: &Connection, table: &str, alias: &str) -> StorageResult<String> {
    Ok(if table_has_column(conn, table, "uuid")? {
        format!("COALESCE({alias}.uuid, '#' || {alias}.id)")
    } else {
        format!("'#' || {alias}.id")
    })
}

/// An archived ledger of an old layout may have been left without the table.
fn has_decisions(conn: &Connection) -> StorageResult<bool> {
    table_has_column(conn, "mandatory_decisions", "record_id")
}

/// The links of the records that `filter` lists, by their local id.
pub fn record_links(
    db_path: &str,
    filter: &RecordFilterPayload,
) -> StorageResult<HashMap<i64, RecordLinks>> {
    let (predicate, params) = filter.predicate("r.");
    with_cached_read_connection(db_path, |conn| {
        let template = if has_decisions(conn)? {
            format!(
                "(SELECT {} FROM mandatory_decisions AS m JOIN mandatory_expenses AS t ON t.id = m.template_id
                  WHERE m.record_id = r.id ORDER BY m.id LIMIT 1)",
                key_sql(conn, "mandatory_expenses", "t")?
            )
        } else {
            "NULL".to_owned()
        };
        let mut stmt = conn
            .prepare(&format!(
                "SELECT r.id, {}, {}, {template}
                 FROM records AS r LEFT JOIN debts AS d ON d.id = r.related_debt_id
                 WHERE {predicate}",
                key_sql(conn, "records", "r")?,
                key_sql(conn, "debts", "d")?,
            ))
            .map_err(sqlite_err)?;
        let rows = stmt
            .query_map(params_from_iter(params.iter()), |row| {
                let links = RecordLinks {
                    key: row.get(1)?,
                    debt_key: row.get(2)?,
                    template_key: row.get(3)?,
                };
                Ok((row.get(0)?, links))
            })
            .map_err(sqlite_err)?;
        rows.collect::<Result<_, _>>().map_err(sqlite_err)
    })
}

fn by_id<T: rusqlite::types::FromSql>(conn: &Connection, sql: &str) -> StorageResult<HashMap<i64, T>> {
    let mut stmt = conn.prepare(sql).map_err(sqlite_err)?;
    let rows = stmt
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .map_err(sqlite_err)?;
    rows.collect::<Result<_, _>>().map_err(sqlite_err)
}

/// The key of every debt and loan, by its local id.
pub fn debt_keys(db_path: &str) -> StorageResult<HashMap<i64, String>> {
    with_cached_read_connection(db_path, |conn| {
        by_id(conn, &format!("SELECT id, {} FROM debts", key_sql(conn, "debts", "debts")?))
    })
}

/// The key of every mandatory template, by its local id.
pub fn template_keys(db_path: &str) -> StorageResult<HashMap<i64, String>> {
    with_cached_read_connection(db_path, |conn| {
        let key = key_sql(conn, "mandatory_expenses", "mandatory_expenses")?;
        by_id(conn, &format!("SELECT id, {key} FROM mandatory_expenses"))
    })
}

/// The key of the record behind each debt payment, by the payment's id. A write-off has none,
/// nor does a payment whose record was deleted.
pub fn debt_payment_record_keys(db_path: &str) -> StorageResult<HashMap<i64, String>> {
    with_cached_read_connection(db_path, |conn| {
        by_id(
            conn,
            &format!(
                "SELECT p.id, {} FROM debt_payments AS p JOIN records AS r ON r.id = p.record_id
                 WHERE p.is_write_off = 0",
                key_sql(conn, "records", "r")?
            ),
        )
    })
}

/// The filter that lists the payments of a template, by the template's local id. A template
/// without linked payments has none.
pub fn template_payment_filters(db_path: &str) -> StorageResult<HashMap<i64, RecordFilterPayload>> {
    let decisions: HashMap<i64, i64> = with_cached_read_connection(db_path, |conn| {
        if !has_decisions(conn)? {
            return Ok(HashMap::new());
        }
        by_id(
            conn,
            "SELECT template_id, MIN(id) FROM mandatory_decisions
             GROUP BY template_id HAVING COUNT(record_id) > 0",
        )
    })?;
    let filter = |decision| RecordFilterPayload {
        template_decision_id: Some(decision),
        ..RecordFilterPayload::default()
    };
    Ok(decisions.into_iter().map(|(id, decision)| (id, filter(decision))).collect())
}

/// What a person calls the template behind [`RecordFilterPayload::template_decision_id`]: its
/// note. `None` when the template is deleted.
pub fn template_name(db_path: &str, decision_id: i64) -> StorageResult<Option<String>> {
    with_cached_read_connection(db_path, |conn| {
        conn.query_row(
            "SELECT COALESCE(NULLIF(TRIM(t.note), ''), t.category)
             FROM mandatory_decisions AS m JOIN mandatory_expenses AS t ON t.id = m.template_id
             WHERE m.id = ?1",
            [decision_id],
            |row| row.get(0),
        )
        .optional()
        .map_err(sqlite_err)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{remove_test_db, wallet_series_test_db};
    use crate::*;

    fn template(db: &str, note: &str) -> i64 {
        mandatory_template_create(
            db,
            &MandatoryTemplateCreatePayload {
                wallet_id: 101,
                amount_original: "10".to_owned(),
                currency: "KZT".to_owned(),
                category: "Bills".to_owned(),
                note: note.to_owned(),
                period: "monthly".to_owned(),
                date: "2026-01-05".to_owned(),
            },
        )
        .unwrap()
        .id
    }

    /// Every test runs on a ledger that syncs and on one that never did.
    fn on_both(name: &str, check: impl Fn(&str, bool)) {
        for synced in [true, false] {
            let db = ledger(name, synced);
            check(&db, synced);
            remove_test_db(&db);
        }
    }

    fn ledger(name: &str, synced: bool) -> String {
        let db = wallet_series_test_db(name);
        let mut conn = Connection::open(&db).unwrap();
        if synced {
            crate::sync_metadata::ensure_sync_metadata(&mut conn).unwrap();
        }
        conn.execute(
            "INSERT INTO wallets (id, name, currency, initial_balance, initial_balance_minor, allow_negative)
             VALUES (101, 'Card', 'KZT', 0, 0, 1)",
            [],
        )
        .unwrap();
        db
    }

    /// Books a planned payment the way the list of auto-payments does.
    fn pay(db: &str, template_id: i64, date: &str) -> i64 {
        Connection::open(db)
            .unwrap()
            .execute("UPDATE mandatory_expenses SET confirm_from = '2026-01-01'", [])
            .unwrap();
        storage_clear_read_connection_cache();
        let result = mandatory_confirm_payments(
            db,
            &[MandatoryConfirmPayload {
                template_id,
                planned_date: date.to_owned(),
                date: date.to_owned(),
                wallet_id: 101,
                amount_original: "10".to_owned(),
            }],
        )
        .unwrap();
        result.created_records[0].id
    }

    fn links(db: &str) -> HashMap<i64, RecordLinks> {
        record_links(db, &RecordFilterPayload::default()).unwrap()
    }

    /// Dates of the records the template's link opens, newest first.
    fn payments(db: &str, template_id: i64) -> Vec<String> {
        let filters = template_payment_filters(db).unwrap();
        let Some(filter) = filters.get(&template_id) else { return Vec::new() };
        let rows = filtered_record_list_rows(db, filter).unwrap();
        rows.into_iter().map(|row| row.date).collect()
    }

    #[test]
    fn a_payment_and_its_template_lead_to_each_other() {
        on_both("links_template", |db, _| template_links(db));
    }

    fn template_links(db: &str) {
        let rent = template(db, "Rent");
        let net = template(db, "Net");
        pay(db, rent, "2026-01-05");
        pay(db, rent, "2026-02-05");
        let other = pay(db, net, "2026-01-05");
        let by_hand = mandatory_add_to_records(
            db,
            &MandatoryAddToRecordsPayload {
                template_id: rent,
                date: "2026-01-20".to_owned(),
                wallet_id: 101,
            },
        )
        .unwrap();

        assert_eq!(payments(db, rent), ["2026-02-05", "2026-01-20", "2026-01-05"]);
        assert_eq!(payments(db, net), ["2026-01-05"]);
        let keys = template_keys(db).unwrap();
        let found = links(db);
        for row in record_list_rows(db).unwrap() {
            let wanted = match (row.id, row.date.as_str()) {
                (id, _) if id == other => Some(&keys[&net]),
                _ => Some(&keys[&rent]),
            };
            assert_eq!(found[&row.id].template_key.as_ref(), wanted, "{}", row.date);
        }
        assert_eq!(by_hand.date, "2026-01-20");
        let filters = template_payment_filters(db).unwrap();
        let name = |id: i64| template_name(db, filters[&id].template_decision_id.unwrap()).unwrap();
        assert_eq!((name(rent).as_deref(), name(net).as_deref()), (Some("Rent"), Some("Net")));
    }

    #[test]
    fn earlier_payments_are_linked_once_when_one_template_fits() {
        on_both("links_earlier", |db, _| earlier_links(db));
    }

    fn earlier_links(db: &str) {
        let rent = template(db, "Rent");
        // Two alike: only the amount tells them apart.
        let small = template(db, "Net");
        let big = template(db, "Net");
        let conn = Connection::open(db).unwrap();
        conn.execute("UPDATE mandatory_expenses SET amount_original_minor = 2000 WHERE id = ?1", [big])
            .unwrap();
        for id in [rent, small, big, big] {
            let date = format!("2026-01-{:02}", 10 + record_list_rows(db).unwrap().len());
            let payload = MandatoryAddToRecordsPayload { template_id: id, date, wallet_id: 101 };
            mandatory_add_to_records(db, &payload).unwrap();
        }
        // As an earlier version left them; the rent has another amount since.
        conn.execute("DELETE FROM mandatory_decisions", []).unwrap();
        conn.execute(
            "UPDATE records SET amount_original_minor = 700 WHERE note = 'Rent'",
            [],
        )
        .unwrap();
        let last: i64 = conn
            .query_row("SELECT MAX(id) FROM records WHERE type = 'mandatory_expense'", [], |row| row.get(0))
            .unwrap();
        conn.execute("UPDATE records SET amount_original_minor = 3000 WHERE id = ?1", [last]).unwrap();
        conn.execute("DELETE FROM schema_meta WHERE key = 'mandatory_earlier_payments_linked'", [])
            .unwrap();
        assert!(template_payment_filters(db).unwrap().is_empty());

        initialize_database(db).unwrap();
        let counts = || [rent, small, big].map(|id| payments(db, id).len());
        assert_eq!(counts(), [1, 1, 1], "the last one fits neither and has no link");
        initialize_database(db).unwrap();
        assert_eq!(counts(), [1, 1, 1]);
        // Once: what loses its link later is not looked at again.
        conn.execute("DELETE FROM mandatory_decisions", []).unwrap();
        initialize_database(db).unwrap();
        assert_eq!(counts(), [0, 0, 0]);
    }

    #[test]
    fn restored_and_imported_templates_get_their_payments_back() {
        on_both("links_restored", |db, _| {
            let rent = template(db, "Rent");
            template(db, "Net");
            pay(db, rent, "2026-01-05");
            let (copy, table) = (format!("{db}.json"), format!("{db}.csv"));
            export_full_backup_json(db, &copy).unwrap();
            import_full_backup_json(db, &copy).unwrap();
            assert_eq!(payments(db, rent), ["2026-01-05"]);

            export_mandatory_csv(db, &table).unwrap();
            import_mandatory_csv(db, &table).unwrap();
            assert_eq!(payments(db, rent), ["2026-01-05"]);
            std::fs::remove_file(&copy).unwrap();
            std::fs::remove_file(&table).unwrap();
        });
    }

    #[test]
    fn links_survive_renumbering_and_end_with_either_side() {
        on_both("links_renumber", renumbered_links);
    }

    fn renumbered_links(db: &str, synced: bool) {
        let first = template(db, "First");
        let second = template(db, "Second");
        pay(db, first, "2026-01-05");
        pay(db, second, "2026-02-05");
        let filter = |id: i64| template_payment_filters(db).unwrap().remove(&id);
        let kept = filter(second).unwrap();
        let record = |date: &str| {
            let rows = record_list_rows(db).unwrap();
            rows.into_iter().find(|row| row.date == date).unwrap().id
        };
        let before = links(db)[&record("2026-02-05")].clone();

        // The template and the record before them go, so both get other ids.
        assert!(mandatory_template_delete(db, first).unwrap());
        assert_eq!(links(db)[&record("2026-01-05")].template_key, None);
        delete_standalone_record(db, record("2026-01-05")).unwrap();
        let (moved, key) = template_keys(db).unwrap().into_iter().next().unwrap();
        assert_ne!(moved, second);
        let after = links(db)[&record("2026-02-05")].clone();
        assert_eq!(after.template_key, Some(key));
        assert_eq!(after == before, synced, "a uuid stays, an id does not");
        assert_eq!(filter(moved), Some(kept.clone()), "the filter in the history stays right");
        assert_eq!(filtered_record_list_rows(db, &kept).unwrap()[0].date, "2026-02-05");

        delete_standalone_record(db, record("2026-02-05")).unwrap();
        assert_eq!(filter(moved), None);
    }

    #[test]
    fn a_debt_and_its_records_lead_to_each_other_but_a_write_off_to_none() {
        on_both("links_debt", |db, _| debt_links(db));
    }

    fn debt_links(db: &str) {
        let debt = debt_create(
            db,
            &DebtCreatePayload {
                kind: "debt".to_owned(),
                contact_name: "Friend".to_owned(),
                wallet_id: 101,
                amount: "100".to_owned(),
                currency: "KZT".to_owned(),
                created_at: "2026-01-01".to_owned(),
                note: String::new(),
            },
        )
        .unwrap();
        let payment = DebtPaymentRequestPayload {
            debt_id: debt.id,
            wallet_id: Some(101),
            amount: "30".to_owned(),
            payment_date: "2026-01-10".to_owned(),
            note: String::new(),
        };
        let paid = debt_register_payment_validated(db, &payment).unwrap();
        let written_off = debt_register_write_off_validated(
            db,
            &DebtPaymentRequestPayload { wallet_id: None, amount: "5".to_owned(), ..payment },
        )
        .unwrap();

        let uuid = debt_keys(db).unwrap()[&debt.id].clone();
        let found = links(db);
        assert_eq!(found.len(), 2, "the opening of the debt and one payment");
        assert!(found.values().all(|links| links.debt_key.as_ref() == Some(&uuid)));
        let records = debt_payment_record_keys(db).unwrap();
        assert_eq!(records[&paid.id], found[&paid.record_id.unwrap()].key);
        assert_eq!(records.get(&written_off.id), None);
    }

    #[test]
    fn an_old_layout_without_decisions_has_no_template_links() {
        let db = crate::test_support::create_balance_test_db();
        assert!(template_payment_filters(&db).unwrap().is_empty());
        assert!(links(&db).values().all(|links| links.template_key.is_none()));
        remove_test_db(&db);
    }

    #[test]
    fn a_key_leads_to_the_same_record_after_the_ledger_has_changed() {
        on_both("links_current_key", |db, synced| {
            let rent = template(db, "Rent");
            let first = pay(db, rent, "2026-01-05");
            for date in ["2026-02-05", "2026-03-05", "2026-04-05"] {
                pay(db, rent, date);
            }
            let id_of = |date: &str| {
                let rows = record_list_rows(db).unwrap();
                rows.into_iter().find(|row| row.date == date).unwrap().id
            };
            let since = ledger_revision(db);
            let kept = links(db)[&id_of("2026-03-05")].key.clone();
            let deleted = links(db)[&first].key.clone();
            delete_operations_selection(db, &[first], &[]).unwrap();
            // Goes in front of the rest and gives every one of them another id.
            let early = MandatoryAddToRecordsPayload {
                template_id: rent,
                date: "2026-01-02".to_owned(),
                wallet_id: 101,
            };
            mandatory_add_to_records(db, &early).unwrap();
            delete_operations_selection(db, &[id_of("2026-02-05")], &[]).unwrap();

            let now = |key: &str, since| current_row_key(db, KeyedRow::Record, key, since);
            assert_eq!(now(&kept, since).unwrap(), links(db)[&id_of("2026-03-05")].key);
            assert_eq!(now(&deleted, since), synced.then_some(deleted.clone()));
            assert_eq!(now("#1", ledger_revision(db)).as_deref(), Some("#1"));

            debt_replace_rows(db, &[], &[]).unwrap();
            assert_eq!(now("#1", since), None, "the tables were replaced");
        });
    }

    /// What each record is linked with, told by contents: the ids and uuids change on import.
    fn linked_with(db: &str) -> Vec<String> {
        let debts: HashMap<_, _> = debt_keys(db).unwrap().into_iter().map(|(id, key)| (key, id)).collect();
        let templates: HashMap<_, _> =
            template_keys(db).unwrap().into_iter().map(|(id, key)| (key, id)).collect();
        let payments: HashMap<_, _> =
            debt_payment_record_keys(db).unwrap().into_iter().map(|(id, key)| (key, id)).collect();
        let found = links(db);
        let mut rows: Vec<_> = record_list_rows(db)
            .unwrap()
            .into_iter()
            .map(|row| {
                let link = &found[&row.id];
                format!(
                    "{} {} {} debt {:?} payment {:?} template {:?}",
                    row.date,
                    row.note,
                    row.amount_original,
                    link.debt_key.as_ref().map(|key| debts[key]),
                    payments.get(&link.key),
                    link.template_key.as_ref().map(|key| templates[key]),
                )
            })
            .collect();
        rows.sort();
        rows
    }

    fn decisions(db: &str) -> Vec<(i64, String, String, bool)> {
        let conn = Connection::open(db).unwrap();
        let mut stmt = conn
            .prepare(
                "SELECT template_id, planned_date, status, record_id IS NOT NULL
                 FROM mandatory_decisions ORDER BY id",
            )
            .unwrap();
        let rows = stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)));
        rows.unwrap().collect::<Result<_, _>>().unwrap()
    }

    /// A debt and a loan with payments, and two templates only their payments tell apart.
    fn ledger_with_links(db: &str) -> [i64; 2] {
        for kind in ["debt", "loan"] {
            let debt = debt_create(
                db,
                &DebtCreatePayload {
                    kind: kind.to_owned(),
                    contact_name: "Friend".to_owned(),
                    wallet_id: 101,
                    amount: "100".to_owned(),
                    currency: "KZT".to_owned(),
                    created_at: "2026-01-10".to_owned(),
                    note: String::new(),
                },
            )
            .unwrap();
            for amount in ["30", "30", "20"] {
                let payment = DebtPaymentRequestPayload {
                    debt_id: debt.id,
                    wallet_id: Some(101),
                    amount: amount.to_owned(),
                    payment_date: "2026-01-12".to_owned(),
                    note: String::new(),
                };
                debt_register_payment_validated(db, &payment).unwrap();
            }
        }
        let twins = [template(db, "Net"), template(db, "Net")];
        for id in [twins[1], twins[0]] {
            pay(db, id, "2026-01-05");
            let payload =
                MandatoryAddToRecordsPayload { template_id: id, date: "2026-01-20".to_owned(), wallet_id: 101 };
            mandatory_add_to_records(db, &payload).unwrap();
        }
        twins
    }

    #[test]
    fn operations_imported_from_a_file_keep_their_links() {
        on_both("links_operations_import", |db, _| {
            ledger_with_links(db);
            let (linked, decided) = (linked_with(db), decisions(db));
            assert_eq!(linked.iter().filter(|row| row.ends_with("template None")).count(), 8);
            let table = format!("{db}.csv");
            export_records_csv(db, &table).unwrap();
            for _ in 0..2 {
                let result = import_records_csv(db, &table).unwrap();
                assert_eq!((result.imported, result.skipped), (12, 0), "{:?}", result.errors);
                assert_eq!(linked_with(db), linked);
                assert_eq!(decisions(db), decided);
            }
            std::fs::remove_file(&table).unwrap();
        });
    }

    /// Rewrites every row of an exported file: its values by column name.
    fn edit_table(path: &str, drop_columns: &[&str], edit: impl Fn(&mut HashMap<String, String>) -> bool) {
        let mut reader = ::csv::Reader::from_path(path).unwrap();
        let headers: Vec<String> = reader.headers().unwrap().iter().map(str::to_owned).collect();
        let kept: Vec<_> = headers.iter().filter(|name| !drop_columns.contains(&name.as_str())).collect();
        let rows: Vec<HashMap<String, String>> =
            reader.deserialize().collect::<Result<_, _>>().unwrap();
        let mut writer = ::csv::Writer::from_path(path).unwrap();
        writer.write_record(&kept).unwrap();
        for mut row in rows {
            if edit(&mut row) {
                writer.write_record(kept.iter().map(|name| &row[name.as_str()])).unwrap();
            }
        }
        writer.flush().unwrap();
    }

    #[test]
    fn a_tkinter_file_keeps_debts_and_adds_no_second_record() {
        on_both("links_tkinter_import", |db, _| {
            ledger_with_links(db);
            let linked = linked_with(db);
            let table = format!("{db}.csv");
            export_records_csv(db, &table).unwrap();
            edit_table(&table, &["record_id", "related_debt_id"], |_| true);
            for _ in 0..2 {
                let result = import_records_csv(db, &table).unwrap();
                assert_eq!((result.imported, result.skipped), (12, 0), "{:?}", result.errors);
                assert_eq!(linked_with(db), linked);
            }
            std::fs::remove_file(&table).unwrap();
        });
    }

    #[test]
    fn payments_keep_their_template_when_the_journal_or_the_file_changed() {
        on_both("links_changed_import", |db, _| {
            let twins = ledger_with_links(db);
            let linked = linked_with(db);
            let table = format!("{db}.csv");
            export_records_csv(db, &table).unwrap();
            // An operation before the others moves every number after the export.
            let early = crate::test_support::standalone_create_payload("2026-01-01", 101, "Early");
            create_standalone_record(db, &early).unwrap();
            import_records_csv(db, &table).unwrap();
            assert_eq!(linked_with(db), linked);

            // One of two alike gets another amount in the file, the other leaves it.
            export_records_csv(db, &table).unwrap();
            let filters = template_payment_filters(db).unwrap();
            let of = |id: i64| filtered_record_list_rows(db, &filters[&id]).unwrap();
            let edited = of(twins[1])[0].id.to_string();
            let removed = of(twins[0])[0].id.to_string();
            edit_table(&table, &[], |row| {
                if row["record_id"] == edited {
                    row.insert("amount_original".to_owned(), "15".to_owned());
                    row.insert("amount_base".to_owned(), "15".to_owned());
                }
                row["record_id"] != removed
            });
            let result = import_records_csv(db, &table).unwrap();
            assert_eq!(result.errors, Vec::<String>::new());
            let amounts = |id: i64| {
                let filters = template_payment_filters(db).unwrap();
                let rows = filtered_record_list_rows(db, &filters[&id]).unwrap();
                rows.iter().map(|row| row.amount_original).collect::<Vec<_>>()
            };
            assert_eq!(amounts(twins[1]), [1500, 1000]);
            assert_eq!(amounts(twins[0]), [1000]);
            std::fs::remove_file(&table).unwrap();
        });
    }

    #[test]
    fn links_an_earlier_import_dropped_come_back_once() {
        on_both("links_dropped_by_import", |db, _| {
            let rent = template(db, "Rent");
            let gym = template(db, "Gym");
            pay(db, rent, "2026-01-05");
            pay(db, rent, "2026-02-05");
            let payload =
                MandatoryAddToRecordsPayload { template_id: gym, date: "2026-01-20".to_owned(), wallet_id: 101 };
            mandatory_add_to_records(db, &payload).unwrap();
            let linked = linked_with(db);
            // What the import of an earlier version left.
            let conn = Connection::open(db).unwrap();
            conn.execute("UPDATE mandatory_decisions SET record_id = NULL", []).unwrap();
            conn.execute(
                "INSERT OR REPLACE INTO schema_meta (key, value)
                 VALUES ('mandatory_earlier_payments_linked', '1')",
                [],
            )
            .unwrap();
            storage_clear_read_connection_cache();
            assert_ne!(linked_with(db), linked);

            initialize_database(db).unwrap();
            storage_clear_read_connection_cache();
            assert_eq!(linked_with(db), linked);
            let paid = decisions(db);
            assert_eq!(paid.iter().filter(|row| !row.1.starts_with("manual:") && row.3).count(), 2);
            initialize_database(db).unwrap();
            assert_eq!(decisions(db), paid);
        });
    }
}
