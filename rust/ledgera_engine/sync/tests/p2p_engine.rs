//! Convergence tests for the P2P sync engine: two or three ledgers exchange
//! changes directly through `changes_since` / `apply`, without the network.

use ledgera_engine_storage::{
    BudgetCreatePayload, DebtCreatePayload, DebtPaymentRequestPayload, GoalDraft, GoalMoney,
    MandatoryConfirmPayload, MandatorySkipPayload, MandatoryTemplateCreatePayload,
    StandaloneRecordCreatePayload, TransferCreatePayload, TransferUpdatePayload,
    WalletCreatePayload, asset_activate, asset_add_snapshot, asset_create, asset_deactivate,
    asset_delete, asset_erase, audit_run, budget_create, budget_delete, budget_update_limit,
    create_standalone_record, create_transfer, create_wallet, dashboard_payload, debt_create,
    debt_delete, debt_delete_payment, debt_register_payment_validated, delete_operations_selection,
    delete_standalone_record, delete_transfer, delete_wallet, distribution_create_item,
    distribution_create_subitem, distribution_update_item_pct, export_full_backup_json,
    export_records_csv, goal_add, goal_create, goal_delete, goal_set_completed, goal_update,
    import_full_backup_json, import_records_csv, initialize_database, ledger_revision,
    mandatory_confirm_payments, mandatory_pending_payments, mandatory_skip_payments,
    mandatory_template_create, mandatory_template_delete, normalize_tag_colors, update_transfer,
};
use ledgera_engine_sync::p2p::{SyncEngine, hlc};
use rusqlite::{Connection, params_from_iter};
use std::path::PathBuf;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "ledgera-p2p-{name}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|value| value.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

struct Device {
    path: String,
    engine: SyncEngine,
}

impl Device {
    fn new(dir: &std::path::Path, name: &str, joins: bool) -> Self {
        let path = dir
            .join(format!("{name}.db"))
            .to_string_lossy()
            .into_owned();
        initialize_database(&path).unwrap();
        let engine = SyncEngine::open(&path).unwrap();
        if joins {
            engine.join_existing_group().unwrap();
        }
        Self { path, engine }
    }

    fn conn(&self) -> Connection {
        let conn = Connection::open(&self.path).unwrap();
        conn.pragma_update(None, "foreign_keys", "ON").unwrap();
        conn
    }

    fn sql(&self, sql: &str, params: &[&dyn rusqlite::ToSql]) {
        self.conn().execute(sql, params).unwrap();
    }

    fn rows(&self, sql: &str) -> Vec<Vec<String>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(sql).unwrap();
        let count = stmt.column_count();
        let mut rows: Vec<Vec<String>> = stmt
            .query_map(params_from_iter(Vec::<String>::new()), |row| {
                (0..count)
                    .map(|index| {
                        Ok(match row.get_ref(index)? {
                            rusqlite::types::ValueRef::Null => "NULL".to_owned(),
                            rusqlite::types::ValueRef::Integer(v) => v.to_string(),
                            rusqlite::types::ValueRef::Real(v) => v.to_string(),
                            rusqlite::types::ValueRef::Text(v) => {
                                String::from_utf8_lossy(v).into_owned()
                            }
                            rusqlite::types::ValueRef::Blob(_) => "blob".to_owned(),
                        })
                    })
                    .collect()
            })
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        rows.sort();
        rows
    }

    fn one(&self, sql: &str) -> Vec<String> {
        self.rows(sql).into_iter().next().unwrap_or_default()
    }

    fn pull_from(&self, other: &Device) -> ledgera_engine_sync::p2p::ApplyReport {
        other.engine.ingest().unwrap();
        self.engine.ingest().unwrap();
        let peer = other.engine.device_id().to_owned();
        let mut cursor = self.engine.peer_cursor(&peer).unwrap();
        let mut report = Default::default();
        let me = self.engine.device_id().to_owned();
        loop {
            // As the server does: no echo of this device's own versions,
            // except when it starts over from 0.
            let echo_of = (cursor > 0).then_some(me.as_str());
            let (changes, more) = other.engine.changes_since(cursor, 3, echo_of).unwrap();
            if let Some(last) = changes.last() {
                report = self.engine.apply(&changes).unwrap();
                cursor = last.lseq;
            }
            if !more {
                break;
            }
        }
        self.engine
            .save_peer(&peer, None, Some(cursor), None)
            .unwrap();
        self.engine.settle_waiting().unwrap();
        report
    }

    fn snapshot(&self) -> Vec<Vec<Vec<String>>> {
        vec![
            self.rows("SELECT uuid, name, system, initial_balance FROM wallets"),
            self.rows(
                "SELECT r.uuid, r.type, r.category, r.amount_original, \
                 COALESCE((SELECT t.uuid FROM transfers t WHERE r.note = '[transfer:' || t.id || ']'), r.note), \
                 w.uuid FROM records r JOIN wallets w ON w.id = r.wallet_id",
            ),
            self.rows("SELECT uuid, name, usage_count FROM tags"),
            self.rows(
                "SELECT r.uuid, t.uuid FROM record_tags rt JOIN records r ON r.id = rt.record_id \
                 JOIN tags t ON t.id = rt.tag_id",
            ),
            self.rows("SELECT uuid, remaining_amount_minor, status FROM debts"),
            self.rows(
                "SELECT d.uuid, m.uuid, d.planned_date, d.status, r.uuid \
                 FROM mandatory_decisions d JOIN mandatory_expenses m ON m.id = d.template_id \
                 LEFT JOIN records r ON r.id = d.record_id",
            ),
            self.rows(
                "SELECT t.uuid, f.uuid, w.uuid, t.amount_original FROM transfers t \
                 JOIN wallets f ON f.id = t.from_wallet_id JOIN wallets w ON w.id = t.to_wallet_id",
            ),
        ]
    }
}

/// Twice: kept and merged rows are re-published.
fn sync(a: &Device, b: &Device) {
    for _ in 0..2 {
        b.pull_from(a);
        a.pull_from(b);
    }
}

fn pair(name: &str) -> (Device, Device) {
    let dir = temp_dir(name);
    (Device::new(&dir, "a", false), Device::new(&dir, "b", true))
}

fn add_wallet(device: &Device, name: &str) -> i64 {
    create_wallet(
        &device.path,
        &WalletCreatePayload {
            name: name.to_owned(),
            currency: "KZT".to_owned(),
            initial_balance: "0".to_owned(),
            allow_negative: true,
        },
    )
    .unwrap()
    .id
}

fn add_record(device: &Device, wallet_id: i64, amount: &str, category: &str, tags: &[&str]) -> i64 {
    create_standalone_record(
        &device.path,
        &StandaloneRecordCreatePayload {
            record_type: "expense".to_owned(),
            date: "2026-12-01".to_owned(),
            wallet_id,
            amount_original: amount.to_owned(),
            currency: "KZT".to_owned(),
            rate_at_operation: "1".to_owned(),
            amount_base: amount.to_owned(),
            category: category.to_owned(),
            note: String::new(),
            tags: tags.iter().map(|tag| (*tag).to_owned()).collect(),
        },
    )
    .unwrap()
    .id
}

fn wallet_id(device: &Device, name: &str) -> i64 {
    device.one(&format!("SELECT id FROM wallets WHERE name = '{name}'"))[0]
        .parse()
        .unwrap()
}

#[test]
fn new_rows_reach_the_other_device() {
    let (a, b) = pair("new-rows");
    let wallet = add_wallet(&a, "Card");
    add_record(&a, wallet, "1500", "Food", &["groceries"]);
    sync(&a, &b);
    assert_eq!(a.snapshot(), b.snapshot());
    assert_eq!(b.one("SELECT category FROM records"), vec!["Food"]);
    assert_eq!(b.one("SELECT usage_count FROM tags"), vec!["1"]);
}

#[test]
fn system_wallet_is_one_entity_on_both_devices() {
    let (a, b) = pair("system-wallet");
    a.sql(
        "UPDATE wallets SET initial_balance = 5000 WHERE system = 1",
        &[],
    );
    sync(&a, &b);
    // The joining device takes the group's system wallet, not its own default.
    assert_eq!(
        b.one("SELECT initial_balance FROM wallets WHERE system = 1"),
        vec!["5000"]
    );
    assert_eq!(
        a.rows("SELECT uuid FROM wallets WHERE system = 1"),
        b.rows("SELECT uuid FROM wallets WHERE system = 1")
    );
    assert_eq!(b.rows("SELECT id FROM wallets WHERE system = 1").len(), 1);
}

#[test]
fn later_edit_wins_and_the_loser_is_kept() {
    let (a, b) = pair("lww");
    let wallet = add_wallet(&a, "Card");
    add_record(&a, wallet, "100", "Food", &[]);
    sync(&a, &b);
    a.sql("UPDATE records SET amount_original = 200", &[]);
    std::thread::sleep(std::time::Duration::from_millis(5));
    b.sql("UPDATE records SET amount_original = 300", &[]);
    sync(&a, &b);
    assert_eq!(a.one("SELECT amount_original FROM records"), vec!["300"]);
    assert_eq!(a.snapshot(), b.snapshot());
    assert_eq!(a.engine.conflicts().unwrap().len(), 1);
}

#[test]
fn delete_travels_through_the_deletion_journal() {
    let (a, b) = pair("delete");
    let wallet = add_wallet(&a, "Card");
    add_record(&a, wallet, "100", "Food", &[]);
    add_record(&a, wallet, "200", "Taxi", &[]);
    sync(&a, &b);
    let first: i64 = b.one("SELECT id FROM records WHERE category = 'Food'")[0]
        .parse()
        .unwrap();
    // Storage deletes physically and renumbers ids; peers address rows by uuid.
    assert!(delete_standalone_record(&b.path, first).unwrap());
    sync(&a, &b);
    assert_eq!(
        a.rows("SELECT category FROM records"),
        vec![vec!["Taxi".to_owned()]]
    );
    assert_eq!(a.snapshot(), b.snapshot());
}

fn asset_state(device: &Device) -> [Vec<Vec<String>>; 2] {
    [
        device.rows("SELECT uuid, name, is_active, deactivated_on, deleted_on FROM assets"),
        device.rows(
            "SELECT s.uuid, a.uuid, s.snapshot_date, s.value_minor FROM asset_snapshots s \
             JOIN assets a ON a.id = s.asset_id",
        ),
    ]
}

fn pair_with_asset(name: &str) -> (Device, Device) {
    let (a, b) = pair(name);
    let asset = asset_create(&a.path, "Broker", "bank", "KZT", "1000", "2026-01-01", "").unwrap();
    for (value, date) in [("1100", "2026-02-01"), ("1200", "2026-03-01"), ("1300", "2026-04-01")] {
        asset_add_snapshot(&a.path, asset.id, value, date, "").unwrap();
    }
    sync(&a, &b);
    assert_eq!(asset_state(&b)[1].len(), 4);
    (a, b)
}

fn broker(device: &Device) -> i64 {
    device.one("SELECT id FROM assets WHERE name = 'Broker'")[0].parse().unwrap()
}

fn shown_assets(device: &Device) -> usize {
    dashboard_payload(&device.path).unwrap().assets.len()
}

#[test]
fn a_deleted_asset_is_gone_everywhere_and_its_snapshots_stay() {
    let (a, b) = pair_with_asset("asset-gone");
    asset_delete(&b.path, broker(&b), "2026-04-15").unwrap();
    sync(&a, &b);
    assert_eq!((shown_assets(&a), shown_assets(&b)), (0, 0));
    assert_eq!(asset_state(&a)[1].len(), 4);
    assert_eq!(asset_state(&a), asset_state(&b));
    assert_eq!(
        dashboard_payload(&a.path).unwrap().capital,
        dashboard_payload(&b.path).unwrap().capital
    );
}

#[test]
fn an_asset_valued_on_another_device_after_its_deletion_stays_deleted() {
    let (a, b) = pair_with_asset("asset-gone-valued");
    asset_delete(&a.path, broker(&a), "2026-04-15").unwrap();
    a.engine.ingest().unwrap();
    asset_add_snapshot(&b.path, broker(&b), "1400", "2026-05-01", "").unwrap();
    sync(&a, &b);
    assert_eq!((shown_assets(&a), shown_assets(&b)), (0, 0));
    assert_eq!(asset_state(&a)[1].len(), 5);
    assert_eq!(asset_state(&a), asset_state(&b));
    assert!(a.rows("SELECT uuid FROM sync_pending").is_empty());
}

#[test]
fn a_later_edit_of_a_deleted_asset_brings_it_back_with_its_snapshots() {
    let (a, b) = pair_with_asset("asset-gone-edited");
    asset_delete(&a.path, broker(&a), "2026-04-15").unwrap();
    a.engine.ingest().unwrap();
    asset_deactivate(&b.path, broker(&b), "2026-04-20").unwrap();
    sync(&a, &b);
    assert_eq!((shown_assets(&a), shown_assets(&b)), (1, 1), "the later edit wins");
    assert_eq!(asset_state(&a)[1].len(), 4);
    assert_ne!(asset_state(&a)[0][0][3], "NULL", "the day of the deactivation travels");
    assert_eq!(asset_state(&a), asset_state(&b));
}

#[test]
fn an_erased_asset_leaves_nothing_on_any_device() {
    let (a, b) = pair_with_asset("asset-erased");
    asset_erase(&a.path, broker(&a)).unwrap();
    a.engine.ingest().unwrap();
    // Valued there before the exchange: the value has nothing to belong to.
    asset_add_snapshot(&b.path, broker(&b), "1400", "2026-05-01", "").unwrap();
    sync(&a, &b);
    sync(&a, &b);
    for device in [&a, &b] {
        assert!(device.rows("SELECT id FROM assets").is_empty());
        assert!(device.rows("SELECT id FROM asset_snapshots").is_empty());
    }
}

#[test]
fn a_later_edit_of_an_erased_asset_ends_the_same_on_both_devices() {
    let (a, b) = pair_with_asset("asset-erased-edited");
    asset_erase(&a.path, broker(&a)).unwrap();
    a.engine.ingest().unwrap();
    asset_deactivate(&b.path, broker(&b), "2026-04-20").unwrap();
    sync(&a, &b);
    sync(&a, &b);
    assert_eq!((shown_assets(&a), shown_assets(&b)), (1, 1), "the later edit wins");
    assert_eq!(asset_state(&a), asset_state(&b));
}

#[test]
fn values_of_an_asset_travel_both_ways_and_the_later_of_one_day_stays() {
    let (a, b) = pair_with_asset("asset-values");
    asset_add_snapshot(&b.path, broker(&b), "1500", "2026-06-01", "").unwrap();
    sync(&a, &b);
    asset_add_snapshot(&a.path, broker(&a), "1600", "2026-06-02", "").unwrap();
    later();
    asset_add_snapshot(&b.path, broker(&b), "1700", "2026-06-02", "").unwrap();
    sync(&a, &b);
    for device in [&a, &b] {
        assert_eq!(dashboard_payload(&device.path).unwrap().assets[0].current_value_minor, 170_000);
    }
    assert_eq!(asset_state(&a), asset_state(&b));
}

#[test]
fn goals_wallet_profiles_budgets_and_distribution_travel_both_ways() {
    let (a, b) = pair("planning");
    let planning = |device: &Device| {
        [
            device.rows("SELECT uuid, title, target_amount_minor, is_completed FROM goals"),
            device.rows("SELECT uuid, name, color, icon, allow_negative FROM wallets"),
            device.rows("SELECT uuid, category, limit_base_minor FROM budgets"),
            device.rows("SELECT uuid, name, pct_minor FROM distribution_items"),
            device.rows(
                "SELECT s.uuid, i.uuid, s.name, s.pct_minor FROM distribution_subitems s \
                 JOIN distribution_items i ON i.id = s.item_id",
            ),
        ]
    };
    let id = |device: &Device, table: &str| -> i64 {
        device.one(&format!("SELECT MAX(id) FROM {table}"))[0].parse().unwrap()
    };

    goal_create(&a.path, "Car", "1000", "KZT", None, "", "2026-06-01").unwrap();
    add_wallet(&a, "Card");
    budget_create(
        &a.path,
        BudgetCreatePayload {
            category: "Food",
            scope_type: "category",
            scope_value: "Food",
            start_date: "2026-06-01",
            end_date: "2026-06-30",
            limit_base: 100.0,
            limit_base_minor: 10_000,
            include_mandatory: false,
        },
    )
    .unwrap();
    let item = distribution_create_item(&a.path, "Savings", "", 0, 60.0, 6_000).unwrap();
    distribution_create_subitem(&a.path, item.id, "Fund", 0, 100.0, 10_000).unwrap();
    sync(&a, &b);
    assert_eq!(planning(&a), planning(&b));
    assert!(planning(&b).iter().all(|rows| !rows.is_empty()));

    goal_set_completed(&b.path, id(&b, "goals"), true).unwrap();
    b.sql("UPDATE wallets SET name = 'Visa' WHERE name = 'Card'", &[]);
    budget_update_limit(&b.path, id(&b, "budgets"), 200.0, 20_000).unwrap();
    distribution_update_item_pct(&b.path, id(&b, "distribution_items"), 70.0, 7_000).unwrap();
    let edited = planning(&b);
    sync(&a, &b);
    assert_eq!(planning(&a), edited);

    goal_delete(&a.path, id(&a, "goals")).unwrap();
    budget_delete(&a.path, id(&a, "budgets")).unwrap();
    sync(&a, &b);
    assert!(planning(&b)[0].is_empty() && planning(&b)[2].is_empty());
    assert_eq!(planning(&a), planning(&b));
}

/// Goals with the names of the wallets and assets chosen for them, "chosen" beside those that
/// somebody chose for.
fn goal_money(device: &Device) -> Vec<Vec<String>> {
    device.rows(
        "SELECT g.uuid, g.title, g.is_completed, COALESCE(w.name, a.name, 'chosen')
         FROM goals g JOIN goal_sources s ON s.goal_id = g.id
         LEFT JOIN wallets w ON w.id = s.wallet_id LEFT JOIN assets a ON a.id = s.asset_id",
    )
}

fn sources(device: &Device) -> Vec<String> {
    goal_money(device).into_iter().map(|row| row[3].clone()).collect()
}

fn marked(device: &Device, wallets: &[&str], assets: &[&str]) -> Option<GoalMoney> {
    let ids = |table: &str, names: &[&str]| {
        names
            .iter()
            .map(|name| device.one(&format!("SELECT id FROM {table} WHERE name = '{name}'"))[0].parse().unwrap())
            .collect()
    };
    (!wallets.is_empty() || !assets.is_empty()).then(|| GoalMoney {
        wallet_ids: ids("wallets", wallets),
        asset_ids: ids("assets", assets),
    })
}

fn draft<'a>(title: &'a str, money: Option<&'a GoalMoney>) -> GoalDraft<'a> {
    GoalDraft { title, target_amount: "1000", currency: "KZT", target_date: None, note: "", money }
}

fn goal_id(device: &Device) -> i64 {
    device.one("SELECT id FROM goals")[0].parse().unwrap()
}

/// Two devices with a goal, an asset and two wallets that have other local ids on each.
fn pair_with_goal(name: &str) -> (Device, Device) {
    let (a, b) = pair_with_asset(name);
    add_wallet(&b, "Purse");
    add_wallet(&a, "Card");
    sync(&a, &b);
    goal_add(&a.path, &draft("Flat", None), "2026-06-01").unwrap();
    sync(&a, &b);
    (a, b)
}

fn goal_change(device: &Device) -> ledgera_engine_sync::p2p::Change {
    device.engine.ingest().unwrap();
    let (changes, _) = device.engine.changes_since(0, 1000, None).unwrap();
    changes.into_iter().rfind(|change| change.table == "goals").unwrap()
}

#[test]
fn the_money_chosen_for_a_goal_travels_both_ways() {
    let (a, b) = pair_with_goal("goal-money");
    let version = |device: &Device| goal_change(device).payload.unwrap()["v"].as_i64().unwrap();
    assert_eq!(version(&a), 1, "an older build reads a goal nobody chose money for");

    let money = marked(&a, &["Card"], &["Broker"]);
    goal_update(&a.path, goal_id(&a), &draft("Flat", money.as_ref())).unwrap();
    assert_eq!(version(&a), 2, "an older build asks for an update");
    sync(&a, &b);
    assert_eq!(sources(&b), ["Broker", "Card", "chosen"]);

    let money = marked(&b, &["Purse"], &["Broker"]);
    goal_update(&b.path, goal_id(&b), &draft("House", money.as_ref())).unwrap();
    sync(&a, &b);
    assert_eq!(sources(&a), ["Broker", "Purse", "chosen"]);
    assert_eq!(goal_money(&a), goal_money(&b));

    goal_update(&a.path, goal_id(&a), &draft("House", None)).unwrap();
    sync(&a, &b);
    assert!(goal_money(&b).is_empty(), "all the money again");
    assert!(b.rows("SELECT uuid FROM sync_pending").is_empty());
}

#[test]
fn a_wallet_deleted_elsewhere_does_not_hold_back_the_goal_it_was_chosen_for() {
    let (a, b) = pair_with_goal("goal-money-gone");
    let card: i64 = b.one("SELECT id FROM wallets WHERE name = 'Card'")[0].parse().unwrap();
    delete_wallet(&b.path, card).unwrap();
    b.engine.ingest().unwrap();
    let money = marked(&a, &["Card", "Purse"], &[]);
    goal_update(&a.path, goal_id(&a), &draft("House", money.as_ref())).unwrap();
    sync(&a, &b);
    sync(&a, &b);
    assert_eq!(sources(&b), ["Purse", "chosen"]);
    assert_eq!(goal_money(&a), goal_money(&b));
    assert!(b.rows("SELECT uuid FROM sync_pending").is_empty());
}

#[test]
fn an_edit_of_an_older_build_leaves_the_money_of_the_goal() {
    let (a, b) = pair_with_goal("goal-money-old");
    // The edit of a build that knows no `goal_sources`, made after the choice.
    let money = marked(&a, &["Card"], &[]);
    goal_update(&a.path, goal_id(&a), &draft("Flat", money.as_ref())).unwrap();
    a.engine.ingest().unwrap();
    later();
    goal_set_completed(&b.path, goal_id(&b), true).unwrap();
    let mut old = goal_change(&b);
    old.payload.as_mut().unwrap()["children"].as_object_mut().unwrap().clear();
    a.engine.apply(&[old]).unwrap();
    assert_eq!(sources(&a), ["Card", "chosen"]);

    // That device, updated, gets the money too.
    sync(&a, &b);
    assert_eq!(sources(&b), ["Card", "chosen"]);
    assert_eq!(goal_money(&a), goal_money(&b));
    assert_eq!(goal_money(&b)[0][2], "1", "and the edit stays");
}

/// The device as a build without the days of an asset keeps it.
fn on_an_old_build(device: Device) -> Device {
    let triggers: String = device
        .rows("SELECT name FROM sqlite_master WHERE type = 'trigger' AND tbl_name = 'assets'")
        .iter()
        .map(|row| format!("DROP TRIGGER {};", row[0]))
        .collect();
    device
        .conn()
        .execute_batch(&format!(
            "{triggers}
             ALTER TABLE assets DROP COLUMN deleted_on;
             ALTER TABLE assets DROP COLUMN deactivated_on;
             DELETE FROM sync_state WHERE key = 'asset_dates_read';"
        ))
        .unwrap();
    reopened(device)
}

fn updated(device: Device) -> Device {
    initialize_database(&device.path).unwrap();
    reopened(device)
}

fn reopened(device: Device) -> Device {
    let Device { path, engine } = device;
    drop(engine);
    Device {
        engine: SyncEngine::open(&path).unwrap(),
        path,
    }
}

#[test]
fn an_updated_device_learns_the_days_of_assets_it_used_to_leave_out() {
    type Edit = fn(&Device);
    let cases: [(&str, Edit); 2] = [
        ("deleted", |device| {
            asset_delete(&device.path, broker(device), "2026-03-15").unwrap();
        }),
        ("deactivated", |device| {
            asset_deactivate(&device.path, broker(device), "2026-03-15").unwrap();
        }),
    ];
    for (name, edit) in cases {
        let (a, b) = pair_with_asset(&format!("asset-old-{name}"));
        let b = on_an_old_build(b);
        edit(&a);
        sync(&a, &b);
        let version = a.rows("SELECT uuid, updated_at FROM assets");
        assert_eq!(b.rows("SELECT uuid, updated_at FROM assets"), version);

        let b = updated(b);
        assert_ne!(asset_state(&a), asset_state(&b), "{name}: not known yet");
        sync(&a, &b);
        assert_eq!(asset_state(&a), asset_state(&b), "{name}");
        assert_eq!(
            dashboard_payload(&a.path).unwrap().capital,
            dashboard_payload(&b.path).unwrap().capital,
            "{name}"
        );
        for device in [&a, &b] {
            assert_eq!(
                device.rows("SELECT uuid, updated_at FROM assets"),
                version,
                "{name}: not an edit"
            );
            assert!(device.rows("SELECT id FROM sync_conflicts").is_empty());
        }

        // Read once: the next start goes on from where it was.
        let cursor = b.rows("SELECT device_id, cursor FROM sync_peers");
        let b = reopened(b);
        assert_eq!(b.rows("SELECT device_id, cursor FROM sync_peers"), cursor);
    }
}

#[test]
fn an_asset_edited_by_an_old_build_after_its_deletion_ends_the_same_after_the_update() {
    let (a, b) = pair_with_asset("asset-old-edited");
    let b = on_an_old_build(b);
    asset_delete(&a.path, broker(&a), "2026-03-15").unwrap();
    sync(&a, &b);
    b.sql("UPDATE assets SET note = 'from the old build'", &[]);
    sync(&a, &b);
    assert_eq!(shown_assets(&a), 0, "a build that knows no day clears none");

    let b = updated(b);
    sync(&a, &b);
    assert_eq!((shown_assets(&a), shown_assets(&b)), (0, 0));
    assert_eq!(asset_state(&a), asset_state(&b));
    assert_eq!(
        a.one("SELECT note FROM assets"),
        b.one("SELECT note FROM assets")
    );
}

#[test]
fn an_asset_activated_again_gets_no_day_back_from_an_old_version() {
    let (a, b) = pair_with_asset("asset-old-activated");
    asset_deactivate(&a.path, broker(&a), "2026-03-15").unwrap();
    sync(&a, &b);
    asset_activate(&b.path, broker(&b)).unwrap();
    // Everything is read again, the version with the day first.
    b.sql("UPDATE sync_peers SET cursor = 0", &[]);
    sync(&a, &b);
    assert_eq!(asset_state(&b)[0][0][3], "NULL");
    assert_eq!(asset_state(&a), asset_state(&b));
}

#[test]
fn renumbering_keeps_identity_and_is_not_an_edit() {
    let (a, _b) = pair("renumber");
    let wallet = add_wallet(&a, "Card");
    let first = add_record(&a, wallet, "100", "Food", &["x"]);
    add_record(&a, wallet, "200", "Taxi", &["x"]);
    a.engine.ingest().unwrap();
    let before = a.rows("SELECT uuid, updated_at FROM records WHERE category = 'Taxi'");
    delete_operations_selection(&a.path, &[first], &[]).unwrap();
    assert_eq!(
        a.rows("SELECT uuid, updated_at FROM records WHERE category = 'Taxi'"),
        before
    );
    assert_eq!(
        a.one("SELECT id FROM records WHERE category = 'Taxi'"),
        vec!["1"]
    );
    // The surviving row is not re-published; the deleted one leaves a tombstone.
    let touched = a.rows(
        "SELECT o.op FROM sync_outbox o JOIN records r ON r.uuid = o.uuid WHERE o.synced_at IS NULL",
    );
    assert!(touched.is_empty(), "renumbering logged {touched:?}");
    let deletes =
        a.rows("SELECT table_name FROM sync_outbox WHERE synced_at IS NULL AND op = 'delete'");
    assert_eq!(deletes, vec![vec!["records".to_owned()]]);
}

#[test]
fn deleted_wallet_with_new_records_is_restored() {
    let (a, b) = pair("restore");
    let wallet_a = add_wallet(&a, "Cash");
    sync(&a, &b);
    a.sql("DELETE FROM wallets WHERE id = ?1", &[&wallet_a]);
    add_record(&b, wallet_id(&b, "Cash"), "700", "Taxi", &[]); // offline on B
    sync(&a, &b);
    assert_eq!(
        a.rows("SELECT name FROM wallets WHERE name = 'Cash'").len(),
        1
    );
    assert_eq!(a.one("SELECT category FROM records"), vec!["Taxi"]);
    assert_eq!(a.snapshot(), b.snapshot());
}

fn add_auto_payment(device: &Device, wallet: i64) {
    device.sql(
        "INSERT INTO records (type, date, wallet_id, amount_original, currency, rate_at_operation, \
         amount_base, category, note, period) \
         VALUES ('mandatory_expense', '2026-12-05', ?1, 90000, 'KZT', 1, 90000, 'Housing', 'Rent', 'monthly')",
        &[&wallet],
    );
}

#[test]
fn auto_payment_created_on_both_devices_is_counted_once() {
    let (a, b) = pair("auto-pay");
    let wallet = add_wallet(&a, "Card");
    sync(&a, &b);
    add_auto_payment(&a, wallet);
    add_auto_payment(&b, wallet_id(&b, "Card"));
    sync(&a, &b);
    assert_eq!(a.rows("SELECT id FROM records").len(), 1);
    assert_eq!(a.snapshot(), b.snapshot());
}

#[test]
fn identical_manual_records_keep_their_multiplicity() {
    let (a, b) = pair("multiplicity");
    let wallet = add_wallet(&a, "Card");
    add_record(&a, wallet, "100", "Coffee", &[]);
    add_record(&a, wallet, "100", "Coffee", &[]);
    sync(&a, &b);
    assert_eq!(b.rows("SELECT id FROM records").len(), 2);
    // Two identical auto-payment-looking rows added by hand stay two as well.
    add_auto_payment(&a, wallet);
    add_auto_payment(&a, wallet);
    sync(&a, &b);
    assert_eq!(
        b.rows("SELECT id FROM records WHERE type = 'mandatory_expense'")
            .len(),
        2
    );
    assert_eq!(a.snapshot(), b.snapshot());
}

#[test]
fn same_tag_created_twice_is_merged() {
    let (a, b) = pair("tags");
    let wallet = add_wallet(&a, "Card");
    let record = add_record(&a, wallet, "100", "Food", &[]);
    sync(&a, &b);
    let record_b: i64 = b.one("SELECT id FROM records")[0].parse().unwrap();
    for (device, record) in [(&a, record), (&b, record_b)] {
        let conn = device.conn();
        conn.execute("INSERT INTO tags (name) VALUES ('trip')", [])
            .unwrap();
        let tag = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO record_tags (record_id, tag_id) VALUES (?1, ?2)",
            [record, tag],
        )
        .unwrap();
    }
    sync(&a, &b);
    assert_eq!(a.rows("SELECT id FROM tags").len(), 1);
    assert_eq!(a.snapshot(), b.snapshot());
    assert_eq!(a.one("SELECT usage_count FROM tags"), vec!["1"]);
}

#[test]
fn two_tags_of_one_color_stay_so_on_both_devices() {
    let (a, b) = pair("tag-colors");
    let wallet = add_wallet(&a, "Card");
    add_record(&a, wallet, "100", "Food", &["alpha", "beta"]);
    sync(&a, &b);
    a.sql(
        "UPDATE tags SET color = (SELECT color FROM tags WHERE name = 'alpha')",
        &[],
    );
    sync(&a, &b);
    // What opening the ledger does on the other device.
    normalize_tag_colors(&b.path).unwrap();
    sync(&a, &b);
    for device in [&a, &b] {
        assert_eq!(device.one("SELECT count(DISTINCT color) FROM tags"), vec!["1"]);
    }
    assert_eq!(a.snapshot(), b.snapshot());
}

#[test]
fn debt_balance_is_recomputed_not_copied() {
    let (a, b) = pair("debts");
    a.sql(
        "INSERT INTO debts (contact_name, kind, total_amount_minor, remaining_amount_minor, \
         currency, status, created_at) VALUES ('Ivan', 'debt', 10000, 10000, 'KZT', 'open', '2026-12-01')",
        &[],
    );
    sync(&a, &b);
    let debt_b: i64 = b.one("SELECT id FROM debts")[0].parse().unwrap();
    b.sql(
        "INSERT INTO debt_payments (debt_id, operation_type, principal_paid_minor, payment_date) \
         VALUES (?1, 'debt_repay', 4000, '2026-12-02')",
        &[&debt_b],
    );
    sync(&a, &b);
    assert_eq!(
        a.one("SELECT remaining_amount_minor, status FROM debts"),
        vec!["6000", "open"]
    );
    assert_eq!(a.snapshot(), b.snapshot());
}

/// Both devices pay off the rest of a debt while apart: sync keeps both
/// payments, the debt reads as closed, and the excess is reported so the
/// Debts tab can mark it.
#[test]
fn a_debt_paid_off_on_two_devices_reports_the_excess() {
    let (a, b) = pair("debt-twice");
    a.sql(
        "INSERT INTO debts (contact_name, kind, total_amount_minor, remaining_amount_minor, \
         currency, status, created_at) VALUES ('Ivan', 'debt', 10000, 10000, 'KZT', 'open', '2026-12-01')",
        &[],
    );
    sync(&a, &b);
    for device in [&a, &b] {
        let debt: i64 = device.one("SELECT id FROM debts")[0].parse().unwrap();
        device.sql(
            "INSERT INTO debt_payments (debt_id, operation_type, principal_paid_minor, payment_date) \
             VALUES (?1, 'debt_repay', 10000, '2026-12-02')",
            &[&debt],
        );
    }
    sync(&a, &b);
    assert_eq!(
        a.one("SELECT remaining_amount_minor, status FROM debts"),
        vec!["0", "closed"]
    );
    let debt: i64 = a.one("SELECT id FROM debts")[0].parse().unwrap();
    let overpaid = ledgera_engine_storage::debt_overpaid_minor(&a.path).unwrap();
    assert_eq!(overpaid.get(&debt), Some(&10000));

    // The extra payment is deleted, as the Debts tab asks: the other one still covers the debt.
    let payment: i64 = a.one("SELECT MAX(id) FROM debt_payments")[0].parse().unwrap();
    let left = debt_delete_payment(&a.path, payment, true).unwrap();
    assert_eq!((left.remaining_amount_minor, left.status.as_str()), (0, "closed"));
    assert!(ledgera_engine_storage::debt_overpaid_minor(&a.path).unwrap().is_empty());
    sync(&a, &b);
    for device in [&a, &b] {
        assert_eq!(
            device.one("SELECT remaining_amount_minor, status FROM debts"),
            vec!["0", "closed"]
        );
    }
}

#[test]
fn transfer_with_commission_keeps_its_marker() {
    let (a, b) = pair("transfer");
    let card = add_wallet(&a, "Card");
    let cash = add_wallet(&a, "Cash");
    create_transfer(
        &a.path,
        &TransferCreatePayload {
            from_wallet_id: card,
            to_wallet_id: cash,
            date: "2026-12-03".to_owned(),
            amount: "500".to_owned(),
            currency: "KZT".to_owned(),
            note: String::new(),
            commission_amount: "10".to_owned(),
            commission_currency: "KZT".to_owned(),
        },
    )
    .unwrap();
    // B has an unrelated transfer first, so local transfer ids differ.
    let x = add_wallet(&b, "X");
    let y = add_wallet(&b, "Y");
    create_transfer(
        &b.path,
        &TransferCreatePayload {
            from_wallet_id: x,
            to_wallet_id: y,
            date: "2026-11-01".to_owned(),
            amount: "1".to_owned(),
            currency: "KZT".to_owned(),
            note: String::new(),
            commission_amount: String::new(),
            commission_currency: String::new(),
        },
    )
    .unwrap();
    sync(&a, &b);
    assert_eq!(a.snapshot(), b.snapshot());
    let marker_ok = b.rows(
        "SELECT r.note FROM records r JOIN transfers t ON r.note = '[transfer:' || t.id || ']' \
         WHERE t.amount_original = 500",
    );
    assert_eq!(
        marker_ok.len(),
        1,
        "commission marker must point at the synced transfer"
    );
}

#[test]
fn child_before_parent_waits_then_lands() {
    let (a, b) = pair("parked");
    let wallet = add_wallet(&a, "Card");
    add_record(&a, wallet, "100", "Food", &[]);
    a.engine.ingest().unwrap();
    let (changes, _) = a.engine.changes_since(0, 1000, None).unwrap();
    let records: Vec<_> = changes
        .iter()
        .filter(|c| c.table == "records")
        .cloned()
        .collect();
    let wallets: Vec<_> = changes
        .iter()
        .filter(|c| c.table == "wallets")
        .cloned()
        .collect();
    let report = b.engine.apply(&records).unwrap();
    assert_eq!(report.parked, 1);
    assert!(b.rows("SELECT id FROM records").is_empty());
    b.engine.apply(&wallets).unwrap();
    assert_eq!(b.one("SELECT category FROM records"), vec!["Food"]);
    assert_eq!(b.engine.pending_count().unwrap(), 0);
}

#[test]
fn three_devices_converge_through_a_middle_one() {
    let dir = temp_dir("three");
    let a = Device::new(&dir, "a", false);
    let b = Device::new(&dir, "b", true);
    let c = Device::new(&dir, "c", true);
    let wallet = add_wallet(&a, "Card");
    add_record(&a, wallet, "100", "Food", &["t"]);
    sync(&a, &b);
    sync(&b, &c); // C never talks to A
    assert_eq!(a.snapshot(), c.snapshot());
}

/// Rename on one device collides with a new tag on the other: whichever uuid
/// wins the merge, the merged tag must survive on both devices.
#[test]
fn merged_duplicate_survives_the_losers_tombstone() {
    for (old_name, new_name) in [
        ("food", "trip"),
        ("trip", "food"),
        ("alpha", "zulu"),
        ("zulu", "alpha"),
    ] {
        let (a, b) = pair("merge-tombstone");
        let wallet = add_wallet(&a, "Card");
        add_record(&a, wallet, "100", "Food", &[old_name]);
        sync(&a, &b);
        a.sql(
            "UPDATE tags SET name = ?1 WHERE name = ?2",
            &[&new_name, &old_name],
        );
        b.sql("INSERT INTO tags (name) VALUES (?1)", &[&new_name]);
        sync(&a, &b);
        sync(&a, &b);
        for device in [&a, &b] {
            assert_eq!(
                device
                    .rows(&format!("SELECT name FROM tags WHERE name = '{new_name}'"))
                    .len(),
                1,
                "{old_name}->{new_name}: tag lost"
            );
            assert_eq!(
                device.rows("SELECT * FROM record_tags").len(),
                1,
                "{old_name}->{new_name}: record link lost"
            );
        }
        assert_eq!(a.snapshot(), b.snapshot());
    }
}

/// A change stamped days ahead (a device with a wrong date) waits in
/// sync_pending instead of failing the page, so later changes still arrive.
#[test]
fn far_future_stamp_is_parked_not_fatal() {
    let (a, b) = pair("future-stamp");
    let wallet = add_wallet(&a, "Card");
    add_record(&a, wallet, "100", "Food", &[]);
    a.engine.ingest().unwrap();
    let future_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
        + 7 * 24 * 3600 * 1000;
    let (mut changes, _) = a.engine.changes_since(0, 1000, None).unwrap();
    let record = changes
        .iter_mut()
        .find(|change| change.table == "records")
        .unwrap();
    let parts: Vec<&str> = record.hlc.splitn(3, '-').collect();
    record.hlc = format!("{future_ms:013}-{}-{}", parts[1], parts[2]);
    let report = b.engine.apply(&changes).unwrap();
    assert_eq!(report.parked, 1);
    assert_eq!(
        b.rows("SELECT name FROM wallets WHERE name = 'Card'").len(),
        1
    );
    assert_eq!(b.rows("SELECT * FROM sync_pending").len(), 1);
    // The sync card tells this kind apart: the user can fix the other clock.
    assert_eq!(b.engine.pending_summary().unwrap(), (1, 1));
}

/// The other device edits entries it got from this one after seeing them:
/// ordinary edits, not this device's edits replaced behind its back. Only
/// edits made without seeing the other version are listed.
/// The newcomer's own defaults (the system wallet before the group's version
/// came) exist only to give way: losing them is not a replaced edit.
#[test]
fn a_newcomers_defaults_are_not_listed_as_replaced() {
    let dir = temp_dir("newcomer-defaults");
    let a = Device::new(&dir, "a", false);
    a.sql(
        "UPDATE wallets SET initial_balance = 100000, name = 'Wallet' WHERE system = 1",
        &[],
    );
    let b = Device::new(&dir, "b", true);
    sync(&a, &b);
    assert_eq!(
        b.one("SELECT name FROM wallets WHERE system = 1"),
        vec!["Wallet"]
    );
    assert!(b.engine.conflicts().unwrap().is_empty());
}

#[test]
fn later_edits_of_seen_versions_are_not_listed_as_replaced() {
    let (a, b) = pair("seen-edits");
    let wallet = add_wallet(&a, "Card");
    for category in ["Food", "Taxi", "Rent"] {
        add_record(&a, wallet, "100", category, &[]);
    }
    sync(&a, &b);
    b.sql("UPDATE records SET amount_original = 500", &[]);
    sync(&a, &b);
    assert_eq!(
        a.one("SELECT DISTINCT amount_original FROM records"),
        vec!["500"]
    );
    assert!(a.engine.conflicts().unwrap().is_empty());
    // A later round the other way: still nothing replaced behind anyone's back.
    a.sql("UPDATE records SET amount_original = 700", &[]);
    sync(&a, &b);
    assert!(b.engine.conflicts().unwrap().is_empty());
    // A deletion of seen entries is not listed either.
    b.sql("DELETE FROM records WHERE category = 'Rent'", &[]);
    sync(&a, &b);
    assert!(a.engine.conflicts().unwrap().is_empty());
}

/// Many edits replaced at once are handled at once: all restored, or all
/// kept as they are.
#[test]
fn replaced_edits_can_be_restored_or_kept_all_at_once() {
    let (a, b) = pair("bulk-replaced");
    let wallet = add_wallet(&a, "Card");
    for category in ["Food", "Taxi", "Rent"] {
        add_record(&a, wallet, "100", category, &[]);
    }
    sync(&a, &b);
    // Both edit every record without seeing the other's edit; B's are later.
    a.sql("UPDATE records SET amount_original = 200", &[]);
    std::thread::sleep(std::time::Duration::from_millis(5));
    b.sql("UPDATE records SET amount_original = 300", &[]);
    sync(&a, &b);
    assert_eq!(a.engine.conflict_count().unwrap(), 3);
    // A second replacement of the same entries: still one restore per entry.
    a.sql("UPDATE records SET amount_original = 250", &[]);
    std::thread::sleep(std::time::Duration::from_millis(5));
    b.sql("UPDATE records SET amount_original = 350", &[]);
    sync(&a, &b);
    assert_eq!(a.engine.conflict_count().unwrap(), 6);

    assert_eq!(a.engine.restore_all_conflicts().unwrap(), (3, 0));
    assert_eq!(a.engine.conflict_count().unwrap(), 0);
    sync(&a, &b);
    assert_eq!(
        b.one("SELECT DISTINCT amount_original FROM records"),
        vec!["250"]
    );
    // On B, the restore replaced B's own edits: listed there, kept as they are.
    assert_eq!(b.engine.dismiss_all_conflicts().unwrap(), 3);

    b.sql("UPDATE records SET amount_original = 400", &[]);
    std::thread::sleep(std::time::Duration::from_millis(5));
    a.sql("UPDATE records SET amount_original = 450", &[]);
    sync(&a, &b);
    assert_eq!(b.engine.conflict_count().unwrap(), 3);
    assert_eq!(b.engine.dismiss_all_conflicts().unwrap(), 3);
    assert_eq!(b.engine.conflict_count().unwrap(), 0);
    assert_eq!(
        b.one("SELECT DISTINCT amount_original FROM records"),
        vec!["450"]
    );
}

#[test]
fn replaced_edit_is_listed_and_can_be_restored() {
    let (a, b) = pair("restore");
    let wallet = add_wallet(&a, "Card");
    add_record(&a, wallet, "100", "Food", &[]);
    sync(&a, &b);
    a.sql("UPDATE records SET amount_original = 200", &[]);
    std::thread::sleep(std::time::Duration::from_millis(5));
    b.sql("UPDATE records SET amount_original = 300", &[]);
    sync(&a, &b);
    assert_eq!(a.one("SELECT amount_original FROM records"), vec!["300"]);

    let conflicts = a.engine.conflicts().unwrap();
    assert_eq!(conflicts.len(), 1);
    let replaced = &conflicts[0];
    assert_eq!(replaced.table_name, "records");
    assert_eq!(replaced.won_by, b.engine.device_id());
    assert!(
        replaced.lost_label.contains("200"),
        "{}",
        replaced.lost_label
    );
    assert!(
        replaced.lost_label.contains("Food"),
        "{}",
        replaced.lost_label
    );
    assert!(
        replaced
            .won_label
            .as_deref()
            .is_some_and(|label| label.contains("300")),
        "{:?}",
        replaced.won_label
    );

    // The user's version comes back as a new edit and wins on both devices.
    a.engine.restore_conflict(replaced.id).unwrap();
    assert_eq!(a.one("SELECT amount_original FROM records"), vec!["200"]);
    assert!(a.engine.conflicts().unwrap().is_empty());
    sync(&a, &b);
    assert_eq!(b.one("SELECT amount_original FROM records"), vec!["200"]);
    assert_eq!(a.snapshot(), b.snapshot());
    // Now B's edit is the replaced one, on B.
    assert_eq!(b.engine.conflicts().unwrap().len(), 1);
    let other = b.engine.conflicts().unwrap()[0].id;
    b.engine.dismiss_conflict(other).unwrap();
    assert!(b.engine.conflicts().unwrap().is_empty());
    assert!(b.engine.restore_conflict(other).is_err());
}

#[test]
fn edit_deleted_on_the_other_device_can_be_restored() {
    let (a, b) = pair("restore-deleted");
    let wallet = add_wallet(&a, "Card");
    add_record(&a, wallet, "100", "Food", &[]);
    sync(&a, &b);
    a.sql("UPDATE records SET amount_original = 250", &[]);
    std::thread::sleep(std::time::Duration::from_millis(5));
    let id: i64 = b.one("SELECT id FROM records")[0].parse().unwrap();
    assert!(delete_standalone_record(&b.path, id).unwrap());
    sync(&a, &b);
    assert!(a.rows("SELECT id FROM records").is_empty());

    let conflicts = a.engine.conflicts().unwrap();
    assert_eq!(conflicts.len(), 1);
    assert_eq!(conflicts[0].won_label, None);
    a.engine.restore_conflict(conflicts[0].id).unwrap();
    assert_eq!(a.one("SELECT amount_original FROM records"), vec!["250"]);
    sync(&a, &b);
    assert_eq!(b.one("SELECT amount_original FROM records"), vec!["250"]);
}

#[test]
fn apply_counts_what_took_effect_by_table() {
    let (a, b) = pair("counts");
    let wallet = add_wallet(&a, "Card");
    add_record(&a, wallet, "100", "Food", &[]);
    let report = b.pull_from(&a);
    assert_eq!(report.received_by_table.get("records"), Some(&1));
    assert!(report.received() >= 2, "{report:?}");
    // The same versions again change nothing and count nothing.
    b.engine
        .save_peer(a.engine.device_id(), None, Some(0), None)
        .unwrap();
    assert_eq!(b.pull_from(&a).received(), 0);
}

/// The screens reload when the revision moves: for what another device really
/// changed here, not for echoes of versions this device already holds.
#[test]
fn applied_changes_advance_the_ledger_revision() {
    let (a, b) = pair("revision");
    add_wallet(&a, "Card");
    let before = ledger_revision(&b.path);
    b.pull_from(&a);
    let received = ledger_revision(&b.path);
    assert!(received > before);

    b.engine
        .save_peer(a.engine.device_id(), None, Some(0), None)
        .unwrap();
    b.pull_from(&a);
    assert_eq!(ledger_revision(&b.path), received);

    b.engine.clear_for_replace().unwrap();
    assert!(ledger_revision(&b.path) > received);
}

/// A version goes back to its author only as a placeholder that moves the
/// cursor: no echo of every change after each pull.
#[test]
fn own_versions_do_not_echo_back_to_their_author() {
    let (a, b) = pair("echo");
    add_wallet(&a, "Cash");
    sync(&a, &b);
    let wallet = b.one("SELECT id FROM wallets WHERE name = 'Cash'")[0]
        .parse()
        .unwrap();
    add_record(&b, wallet, "100", "Taxi", &[]);
    a.pull_from(&b);
    let record = b.one("SELECT uuid FROM records")[0].clone();

    let me = b.engine.device_id().to_owned();
    let cursor = b.engine.peer_cursor(a.engine.device_id()).unwrap();
    assert!(cursor > 0);
    a.engine.ingest().unwrap();
    let (changes, _) = a
        .engine
        .changes_since(cursor, 100, Some(me.as_str()))
        .unwrap();
    let echoed = changes
        .iter()
        .find(|change| change.uuid == record)
        .expect("the entry still moves the cursor");
    assert!(echoed.payload.is_none() && echoed.hlc.ends_with("-skip"));
    // Another device gets the full version, and so does the author when it
    // starts over from 0.
    let (changes, _) = a.engine.changes_since(cursor, 100, None).unwrap();
    assert!(
        changes
            .iter()
            .any(|change| change.uuid == record && change.payload.is_some())
    );
    // Applying the placeholder changes nothing on the author.
    let before = b.snapshot();
    let report = b.pull_from(&a);
    assert_eq!(b.snapshot(), before);
    assert_eq!(report.applied, 0);
    sync(&a, &b);
    assert_eq!(a.snapshot(), b.snapshot());
}

/// Ingest skips the scan for rows outside the journal while the counts
/// match, yet a row written without capture is still found and sent.
#[test]
fn rows_written_without_capture_still_enter_the_journal() {
    let (a, b) = pair("enroll-gate");
    let wallet = add_wallet(&a, "Cash");
    add_record(&a, wallet, "5", "Food", &[]);
    a.engine.ingest().unwrap();
    assert_eq!(a.engine.ingest().unwrap(), 0);
    let conn = a.conn();
    let columns: Vec<String> = {
        let mut stmt = conn
            .prepare("SELECT name FROM pragma_table_info('records')")
            .unwrap();
        stmt.query_map([], |row| row.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    };
    let select: Vec<String> = columns
        .iter()
        .map(|column| match column.as_str() {
            "id" => "NULL".to_owned(),
            "uuid" => "'enrolled-later'".to_owned(),
            "category" => "'Books'".to_owned(),
            _ => column.clone(),
        })
        .collect();
    conn.execute_batch(&format!(
        "UPDATE sync_state SET value = '0' WHERE key = 'capture_changes';
         INSERT INTO records ({}) SELECT {} FROM records LIMIT 1;
         UPDATE sync_state SET value = '1' WHERE key = 'capture_changes';",
        columns.join(", "),
        select.join(", ")
    ))
    .unwrap();
    assert_eq!(a.engine.ingest().unwrap(), 1);
    sync(&a, &b);
    assert_eq!(
        b.rows("SELECT category FROM records ORDER BY category"),
        vec![vec!["Books".to_owned()], vec!["Food".to_owned()]]
    );
}

/// Edits of different fields of one record made without seeing each other
/// both survive: the amount from one device, the category from the other.
#[test]
fn edits_of_different_fields_are_merged() {
    let (a, b) = pair("field-merge");
    let wallet = add_wallet(&a, "Card");
    add_record(&a, wallet, "100", "Food", &["trip"]);
    sync(&a, &b);
    a.sql("UPDATE records SET amount_original = 250", &[]);
    std::thread::sleep(std::time::Duration::from_millis(5));
    b.sql("UPDATE records SET category = 'Groceries'", &[]);
    sync(&a, &b);
    let expected = vec!["250".to_owned(), "Groceries".to_owned()];
    assert_eq!(
        a.one("SELECT amount_original, category FROM records"),
        expected
    );
    assert_eq!(
        b.one("SELECT amount_original, category FROM records"),
        expected
    );
    assert_eq!(
        a.one("SELECT updated_at, updated_by FROM records"),
        b.one("SELECT updated_at, updated_by FROM records")
    );
    assert!(a.engine.conflicts().unwrap().is_empty());
    assert!(b.engine.conflicts().unwrap().is_empty());
    assert_eq!(a.snapshot(), b.snapshot());

    // A later edit on top of the merge is an ordinary edit.
    a.sql("UPDATE records SET note = 'weekly'", &[]);
    sync(&a, &b);
    assert_eq!(b.one("SELECT note FROM records"), vec!["weekly"]);
    assert!(b.engine.conflicts().unwrap().is_empty());
}

/// The merge has the stamp of B's later edit in front; B, which asks last, gets
/// it all the same. One that an earlier build kept to itself goes out once more.
#[test]
fn a_merge_reaches_the_author_of_the_later_edit() {
    for kept_back in [false, true] {
        let (a, b) = pair("merge-back");
        let wallet = add_wallet(&a, "Purse");
        add_record(&a, wallet, "100", "Food", &[]);
        add_transfer(&a, "10");
        sync(&a, &b);
        a.sql(
            "UPDATE records SET amount_original = 250 WHERE category = 'Food'",
            &[],
        );
        edit_transfer(&a, "900", "2026-12-03");
        later();
        b.sql(
            "UPDATE records SET note = 'weekly' WHERE category = 'Food'",
            &[],
        );
        edit_transfer(&b, "500", "2026-12-10");
        a.pull_from(&b);
        if kept_back {
            // B has read on without it.
            let last = a.engine.last_lseq().unwrap();
            b.engine
                .save_peer(a.engine.device_id(), None, Some(last), None)
                .unwrap();
            a.sql(
                "DELETE FROM sync_state WHERE key = 'merges_sent_again'",
                &[],
            );
            SyncEngine::attach(&a.path).unwrap();
        }
        b.pull_from(&a);
        for device in [&a, &b] {
            assert_eq!(
                device.rows("SELECT amount_original, note FROM records WHERE category = 'Food'"),
                [["250", "weekly"]]
            );
            assert_transfer(device, "900", "2026-12-10", 3);
        }
        assert_same_and_settled(&a, &b);
    }
}

/// The same field edited on both: the later edit wins as before, and the
/// earlier one is kept among the replaced edits.
#[test]
fn edits_of_the_same_field_are_not_merged() {
    let (a, b) = pair("field-clash");
    let wallet = add_wallet(&a, "Card");
    add_record(&a, wallet, "100", "Food", &[]);
    sync(&a, &b);
    a.sql(
        "UPDATE records SET amount_original = 250, category = 'Cafe'",
        &[],
    );
    std::thread::sleep(std::time::Duration::from_millis(5));
    b.sql("UPDATE records SET category = 'Groceries'", &[]);
    sync(&a, &b);
    let expected = vec!["100".to_owned(), "Groceries".to_owned()];
    assert_eq!(
        a.one("SELECT amount_original, category FROM records"),
        expected
    );
    assert_eq!(
        b.one("SELECT amount_original, category FROM records"),
        expected
    );
    assert_eq!(a.engine.conflict_count().unwrap(), 1);
}

/// A third device gets both edits in either order and ends with the same
/// merged record as the two that made them.
#[test]
fn a_third_device_builds_the_same_merge() {
    let dir = temp_dir("field-merge-three");
    let a = Device::new(&dir, "a", false);
    let b = Device::new(&dir, "b", true);
    let c = Device::new(&dir, "c", true);
    let wallet = add_wallet(&a, "Card");
    add_record(&a, wallet, "100", "Food", &["trip"]);
    sync(&a, &b);
    sync(&a, &c);
    a.sql("UPDATE records SET amount_original = 250", &[]);
    std::thread::sleep(std::time::Duration::from_millis(5));
    b.sql("DELETE FROM record_tags", &[]);
    // C hears from B first, then from A; A and B meet afterwards.
    c.pull_from(&b);
    c.pull_from(&a);
    sync(&a, &b);
    sync(&b, &c);
    sync(&a, &c);
    for device in [&a, &b, &c] {
        assert_eq!(
            device.one("SELECT amount_original FROM records"),
            vec!["250"]
        );
        assert!(device.rows("SELECT * FROM record_tags").is_empty());
        assert!(device.engine.conflicts().unwrap().is_empty());
    }
    assert_eq!(a.snapshot(), c.snapshot());
    assert_eq!(
        a.one("SELECT updated_at FROM records"),
        c.one("SELECT updated_at FROM records")
    );
}

const PLANNED: &str = "2026-12-05";

/// A pair of devices with a monthly template that asks from [`PLANNED`] on.
fn pair_with_template(name: &str) -> (Device, Device) {
    let (a, b) = pair(name);
    let wallet = add_wallet(&a, "Card");
    add_wallet(&a, "Cash box");
    mandatory_template_create(
        &a.path,
        &MandatoryTemplateCreatePayload {
            wallet_id: wallet,
            amount_original: "900".to_owned(),
            currency: "KZT".to_owned(),
            category: "Housing".to_owned(),
            note: "Rent".to_owned(),
            period: "monthly".to_owned(),
            date: PLANNED.to_owned(),
        },
    )
    .unwrap();
    a.sql(
        "UPDATE mandatory_expenses SET confirm_from = ?1",
        &[&PLANNED],
    );
    sync(&a, &b);
    assert_eq!(pending(&a), [PLANNED]);
    assert_eq!(pending(&b), [PLANNED]);
    (a, b)
}

fn pending(device: &Device) -> Vec<String> {
    mandatory_pending_payments(&device.path, "2026-12-20")
        .unwrap()
        .payments
        .into_iter()
        .map(|row| row.planned_date)
        .collect()
}

fn book(device: &Device, wallet: &str, date: &str, amount: &str) {
    let result = mandatory_confirm_payments(
        &device.path,
        &[MandatoryConfirmPayload {
            template_id: 1,
            planned_date: PLANNED.to_owned(),
            date: date.to_owned(),
            wallet_id: wallet_id(device, wallet),
            amount_original: amount.to_owned(),
        }],
    )
    .unwrap();
    assert_eq!(result.created_records.len(), 1);
}

fn skip(device: &Device) {
    let item = MandatorySkipPayload {
        template_id: 1,
        planned_date: PLANNED.to_owned(),
    };
    assert_eq!(mandatory_skip_payments(&device.path, &[item]).unwrap(), 1);
}

/// Lets the next change have a later stamp than the previous one.
fn later() {
    std::thread::sleep(std::time::Duration::from_millis(5));
}

fn amounts(device: &Device) -> Vec<Vec<String>> {
    device.rows("SELECT date, CAST(amount_original AS INTEGER) FROM records")
}

#[test]
fn a_decision_made_on_one_device_holds_on_the_other() {
    let (a, b) = pair_with_template("decision");
    skip(&a);
    sync(&a, &b);
    assert!(pending(&b).is_empty());
    assert!(amounts(&b).is_empty());
    assert_eq!(a.snapshot(), b.snapshot());

    let (a, b) = pair_with_template("decision-paid");
    book(&a, "Card", PLANNED, "900");
    sync(&a, &b);
    assert!(pending(&b).is_empty());
    // Deleted on the other device: offered on neither.
    let id: i64 = b.one("SELECT id FROM records")[0].parse().unwrap();
    delete_standalone_record(&b.path, id).unwrap();
    sync(&a, &b);
    assert!(amounts(&a).is_empty());
    assert!(pending(&a).is_empty() && pending(&b).is_empty());
    assert_eq!(a.snapshot(), b.snapshot());
}

#[test]
fn a_payment_booked_on_two_devices_is_one_record_and_the_later_wins() {
    // Different wallets and dates: two records with identities of their own.
    let (a, b) = pair_with_template("booked-twice");
    book(&a, "Card", PLANNED, "900");
    later();
    book(&b, "Cash box", "2026-12-06", "950");
    sync(&a, &b);
    assert_eq!(amounts(&a), [["2026-12-06", "950"]]);
    assert_eq!(a.snapshot(), b.snapshot());
    assert!(b.engine.conflicts().unwrap().is_empty());

    // The same wallet and date: one record from the start.
    let (a, b) = pair_with_template("booked-same");
    book(&b, "Card", PLANNED, "950");
    later();
    book(&a, "Card", PLANNED, "900");
    sync(&a, &b);
    assert_eq!(amounts(&b), [[PLANNED, "900"]]);
    assert_eq!(a.snapshot(), b.snapshot());
}

#[test]
fn booked_beats_skipped_whichever_came_later() {
    for paid_first in [true, false] {
        let (a, b) = pair_with_template(&format!("beats-{paid_first}"));
        if paid_first {
            book(&a, "Card", PLANNED, "900");
            later();
            skip(&b);
        } else {
            skip(&b);
            later();
            book(&a, "Card", PLANNED, "900");
        }
        sync(&a, &b);
        assert_eq!(a.rows("SELECT status FROM mandatory_decisions"), [["paid"]]);
        assert_eq!(amounts(&b), [[PLANNED, "900"]]);
        assert_eq!(a.snapshot(), b.snapshot());
    }
}

#[test]
fn deleting_the_template_takes_its_decisions_everywhere() {
    let (a, b) = pair_with_template("template-gone");
    book(&a, "Card", PLANNED, "900");
    sync(&a, &b);
    mandatory_template_delete(&a.path, 1).unwrap();
    sync(&a, &b);
    assert!(b.rows("SELECT id FROM mandatory_decisions").is_empty());
    assert_eq!(amounts(&b).len(), 1, "a booked payment stays");
    assert_eq!(a.snapshot(), b.snapshot());

    // Decided here while the template was deleted there: nothing is parked.
    let (a, b) = pair_with_template("template-gone-late");
    mandatory_template_delete(&a.path, 1).unwrap();
    skip(&b);
    a.engine.ingest().unwrap();
    sync(&a, &b);
    for device in [&a, &b] {
        assert!(device.rows("SELECT id FROM mandatory_decisions").is_empty());
        assert!(device.rows("SELECT uuid FROM sync_pending").is_empty());
    }
}

#[test]
fn an_updated_device_reads_the_decisions_it_used_to_skip() {
    let (a, b) = pair_with_template("updated");
    skip(&a);
    sync(&a, &b);
    // As a build without the table leaves the ledger: cursors past the
    // decision, no table and no trace of it in the journal.
    b.conn()
        .execute_batch(
            "DROP TABLE mandatory_decisions;
             DELETE FROM sync_entities WHERE table_name = 'mandatory_decisions';",
        )
        .unwrap();
    initialize_database(&b.path).unwrap();
    assert_eq!(pending(&b), [PLANNED]);
    let b = Device {
        engine: SyncEngine::open(&b.path).unwrap(),
        path: b.path.clone(),
    };
    sync(&a, &b);
    assert!(pending(&b).is_empty());
}

/// What an import must keep, by content: the records get other uuids.
fn links(device: &Device) -> [Vec<Vec<String>>; 3] {
    [
        device.rows(
            "SELECT d.contact_name, r.type, r.date, r.amount_original_minor FROM records r
             JOIN debts d ON d.id = r.related_debt_id",
        ),
        device.rows(
            "SELECT d.contact_name, p.principal_paid_minor, r.date, r.amount_original_minor, r.related_debt_id = d.id
             FROM debt_payments p JOIN debts d ON d.id = p.debt_id LEFT JOIN records r ON r.id = p.record_id",
        ),
        device.rows(
            "SELECT m.note, d.planned_date, d.status, r.date, r.amount_original_minor
             FROM mandatory_decisions d JOIN mandatory_expenses m ON m.id = d.template_id
             LEFT JOIN records r ON r.id = d.record_id",
        ),
    ]
}

/// A file import writes every record anew, so the links have to follow on both devices.
#[test]
fn links_of_operations_imported_from_a_file_reach_the_other_device() {
    let (a, b) = pair_with_template("import-links");
    book(&a, "Card", PLANNED, "900");
    let wallet = wallet_id(&a, "Card");
    let debt = debt_create(
        &a.path,
        &DebtCreatePayload {
            kind: "debt".to_owned(),
            contact_name: "Ivan".to_owned(),
            wallet_id: wallet,
            amount: "100".to_owned(),
            currency: "KZT".to_owned(),
            created_at: "2026-12-01".to_owned(),
            note: String::new(),
        },
    )
    .unwrap();
    for amount in ["30", "20"] {
        let payment = DebtPaymentRequestPayload {
            debt_id: debt.id,
            wallet_id: Some(wallet),
            amount: amount.to_owned(),
            payment_date: "2026-12-02".to_owned(),
            note: String::new(),
        };
        debt_register_payment_validated(&a.path, &payment).unwrap();
    }
    sync(&a, &b);
    let before = links(&a);
    assert_eq!(links(&b), before);

    for device in [&a, &b] {
        later();
        let file = format!("{}.csv", device.path);
        export_records_csv(&device.path, &file).unwrap();
        import_records_csv(&device.path, &file).unwrap();
        assert_eq!(links(device), before);
        sync(&a, &b);
        assert_eq!(links(&a), before);
        assert_eq!(links(&b), before);
        assert_eq!(a.snapshot(), b.snapshot());
        assert_eq!(a.rows("SELECT id FROM records").len(), 4);
    }
}

/// Restores this device's own backup, as a person moving a ledger does.
fn restore_backup(device: &Device) {
    let file = format!("{}.json", device.path);
    export_full_backup_json(&device.path, &file).unwrap();
    import_full_backup_json(&device.path, &file).unwrap();
}

fn system_wallets(device: &Device) -> Vec<Vec<String>> {
    device.rows("SELECT id, uuid, name, initial_balance FROM wallets WHERE system = 1")
}

fn assert_sound_system_wallet(device: &Device) {
    let wallets = system_wallets(device);
    assert_eq!(wallets.len(), 1, "{wallets:?}");
    let findings: Vec<_> = audit_run(&device.path)
        .unwrap()
        .into_iter()
        .filter(|row| row.check == "system_wallet_sanity")
        .map(|row| (row.severity, row.message))
        .collect();
    assert!(
        findings.iter().all(|(severity, _)| severity == "ok"),
        "{findings:?} {wallets:?}"
    );
}

#[test]
fn a_restored_backup_keeps_the_system_wallet_of_the_group() {
    let dir = temp_dir("restore-system-wallet");
    let (a, b) = (Device::new(&dir, "a", false), Device::new(&dir, "b", true));
    a.sql(
        "UPDATE wallets SET initial_balance = 5000, initial_balance_minor = 500000 WHERE system = 1",
        &[],
    );
    add_wallet(&a, "Card");
    add_record(&a, 1, "10", "Food", &["trip"]);
    sync(&a, &b);
    let before = system_wallets(&b);

    restore_backup(&a);
    sync(&a, &b);
    for device in [&a, &b] {
        assert_sound_system_wallet(device);
    }
    assert_eq!(system_wallets(&a), before);
    assert_eq!(system_wallets(&b), before);
    assert_eq!(a.snapshot(), b.snapshot());

    // A device that joins later has a system wallet of its own already.
    let c = Device::new(&dir, "c", true);
    sync(&a, &c);
    assert_sound_system_wallet(&c);
    assert_eq!(system_wallets(&c), before);
    assert_eq!(a.snapshot(), c.snapshot());
}

/// What an earlier build left behind: the restored system wallet was a new row,
/// and the old one, known to the whole group, was deleted.
fn as_restored_by_an_old_build(device: &Device) {
    device.engine.ingest().unwrap();
    device.sql(
        "INSERT INTO wallets (name, currency, initial_balance, initial_balance_minor, system,
            allow_negative, is_active) VALUES ('Moved', 'KZT', 7000, 700000, 1, 0, 1)",
        &[],
    );
    device.sql(
        "UPDATE records SET wallet_id = (SELECT MAX(id) FROM wallets) WHERE wallet_id = 1",
        &[],
    );
    device.sql("DELETE FROM wallets WHERE id = 1", &[]);
}

#[test]
fn a_device_joins_a_group_whose_system_wallet_has_another_uuid() {
    let dir = temp_dir("join-restored-group");
    let a = Device::new(&dir, "a", false);
    a.sql("UPDATE wallets SET allow_negative = 1", &[]);
    add_wallet(&a, "Card");
    add_record(&a, 1, "10", "Food", &[]);
    as_restored_by_an_old_build(&a);
    assert_sound_system_wallet(&a);

    // One is empty, the other brings operations in its own system wallet.
    let empty = Device::new(&dir, "empty", true);
    sync(&a, &empty);
    let used = Device::new(&dir, "used", false);
    used.sql("UPDATE wallets SET allow_negative = 1", &[]);
    add_record(&used, 1, "25", "Taxi", &[]);
    used.engine.ingest().unwrap();
    used.engine.join_existing_group().unwrap();
    sync(&a, &used);
    sync(&a, &empty);

    for device in [&a, &empty, &used] {
        assert_sound_system_wallet(device);
        assert_eq!(system_wallets(device)[0][2..], ["Moved", "7000"]);
        assert_eq!(device.snapshot(), a.snapshot());
        assert_eq!(
            device.one("SELECT COUNT(*) FROM records r JOIN wallets w ON w.id = r.wallet_id WHERE w.system = 1"),
            ["2"]
        );
    }
}

#[test]
fn a_backup_of_a_ledger_with_budgets_of_two_devices_restores() {
    let (a, b) = pair("budgets_backup");
    let budget = |device: &Device, end: &str| {
        budget_create(
            &device.path,
            BudgetCreatePayload {
                category: "Food",
                scope_type: "category",
                scope_value: "Food",
                start_date: "2026-06-01",
                end_date: end,
                limit_base: 100.0,
                limit_base_minor: 10_000,
                include_mandatory: false,
            },
        )
        .unwrap();
    };
    // Neither device knows of the budget of the other yet.
    budget(&a, "2026-06-30");
    budget(&b, "2026-06-15");
    sync(&a, &b);
    let budgets = "SELECT category, start_date, end_date FROM budgets";
    let both = a.rows(budgets);
    assert_eq!(both.len(), 2);

    let backup = format!("{}.json", a.path);
    export_full_backup_json(&a.path, &backup).unwrap();
    import_full_backup_json(&a.path, &backup).unwrap();
    assert_eq!(a.rows(budgets), both);
}

/// The device asks first, as in every exchange it begins.
fn sync_asking(first: &Device, other: &Device) {
    for _ in 0..3 {
        first.pull_from(other);
        other.pull_from(first);
    }
}

fn assert_same_and_settled(a: &Device, b: &Device) {
    assert_eq!(a.snapshot(), b.snapshot());
    for device in [a, b] {
        assert_eq!(device.engine.pending_count().unwrap(), 0);
    }
}

/// The last operation with a tag is deleted on A, which drops the tag, while B adds one with it.
#[test]
fn an_operation_arrives_although_its_tag_is_deleted_here() {
    for a_asks in [true, false] {
        let (a, b) = pair("tag-deleted");
        let card = add_wallet(&a, "Card");
        let only = add_record(&a, card, "100", "Food", &["trip"]);
        sync(&a, &b);
        delete_standalone_record(&a.path, only).unwrap();
        later();
        add_record(&b, wallet_id(&b, "Card"), "777", "Taxi", &["trip"]);
        if a_asks {
            sync_asking(&a, &b);
        } else {
            sync_asking(&b, &a);
        }
        assert_eq!(a.rows("SELECT category FROM records"), [["Taxi"]]);
        assert_same_and_settled(&a, &b);
    }
}

/// The tag was deleted everywhere and made again, and its row comes after the operation.
#[test]
fn a_tag_made_again_is_not_lost_from_an_operation_on_an_earlier_page() {
    let (a, b) = pair("tag-again");
    let card = add_wallet(&a, "Card");
    let only = add_record(&a, card, "100", "Food", &["trip"]);
    sync(&a, &b);
    delete_standalone_record(&a.path, only).unwrap();
    sync(&a, &b);
    later();
    let card_b = wallet_id(&b, "Card");
    add_record(&b, card_b, "777", "Taxi", &["trip"]);
    b.engine.ingest().unwrap();
    for _ in 0..4 {
        add_record(&b, card_b, "5", "Bus", &[]);
    }
    b.engine.ingest().unwrap();
    b.sql("UPDATE tags SET color = '#00897B' WHERE name = 'trip'", &[]);
    b.engine.ingest().unwrap();
    sync_asking(&a, &b);
    assert_eq!(a.rows("SELECT record_id FROM record_tags").len(), 1);
    assert_same_and_settled(&a, &b);
}

/// A debt is deleted on A, where its operations stay, while B pays a part of it.
#[test]
fn a_payment_arrives_although_its_debt_is_deleted_here() {
    let (a, b) = pair("debt-deleted");
    let wallet_id_a = add_wallet(&a, "Card");
    debt_create(
        &a.path,
        &DebtCreatePayload {
            kind: "debt".into(),
            contact_name: "Bob".into(),
            wallet_id: wallet_id_a,
            amount: "1000".into(),
            currency: "KZT".into(),
            created_at: "2026-12-01".into(),
            note: String::new(),
        },
    )
    .unwrap();
    sync(&a, &b);
    let debt = |device: &Device| {
        device.one("SELECT id FROM debts")[0]
            .parse::<i64>()
            .unwrap()
    };
    debt_delete(&a.path, debt(&a)).unwrap();
    later();
    debt_register_payment_validated(
        &b.path,
        &DebtPaymentRequestPayload {
            debt_id: debt(&b),
            wallet_id: Some(wallet_id(&b, "Card")),
            amount: "300".into(),
            payment_date: "2026-12-05".into(),
            note: String::new(),
        },
    )
    .unwrap();
    sync_asking(&a, &b);
    assert_eq!(a.rows("SELECT id FROM records").len(), 2);
    assert_same_and_settled(&a, &b);
}

#[test]
fn an_unsent_tagged_operation_arrives_after_a_restore_here() {
    let (a, b) = pair("tag-restore");
    let card = add_wallet(&a, "Card");
    add_record(&a, card, "100", "Food", &["trip"]);
    sync(&a, &b);
    let backup = format!("{}.json", a.path);
    export_full_backup_json(&a.path, &backup).unwrap();
    add_record(&b, wallet_id(&b, "Card"), "777", "Taxi", &["trip"]);
    later();
    import_full_backup_json(&a.path, &backup).unwrap();
    sync_asking(&a, &b);
    assert_eq!(a.rows("SELECT id FROM records").len(), 2);
    assert_same_and_settled(&a, &b);
}

fn add_transfer(device: &Device, commission: &str) -> i64 {
    let (from, to) = (add_wallet(device, "Card"), add_wallet(device, "Cash"));
    create_transfer(
        &device.path,
        &TransferCreatePayload {
            from_wallet_id: from,
            to_wallet_id: to,
            date: "2026-12-03".to_owned(),
            amount: "500".to_owned(),
            currency: "KZT".to_owned(),
            note: String::new(),
            commission_amount: commission.to_owned(),
            commission_currency: if commission.is_empty() {
                String::new()
            } else {
                "KZT".to_owned()
            },
        },
    )
    .unwrap();
    transfer_id(device)
}

fn transfer_id(device: &Device) -> i64 {
    device.one("SELECT id FROM transfers")[0].parse().unwrap()
}

fn edit_transfer(device: &Device, amount: &str, date: &str) {
    update_transfer(
        &device.path,
        transfer_id(device),
        &TransferUpdatePayload {
            from_wallet_id: wallet_id(device, "Card"),
            to_wallet_id: wallet_id(device, "Cash"),
            date: date.to_owned(),
            amount: amount.to_owned(),
            currency: "KZT".to_owned(),
            note: String::new(),
        },
    )
    .unwrap();
}

/// The transfer, both its operations and the commission say `amount` on `date`.
fn assert_transfer(device: &Device, amount: &str, date: &str, operations: usize) {
    assert_eq!(
        device.rows("SELECT amount_original, amount_base_minor / 100, date FROM transfers"),
        [[amount, amount, date]]
    );
    assert_eq!(
        device.rows("SELECT type, amount_original, amount_base_minor / 100, date FROM records WHERE transfer_id IS NOT NULL"),
        [["expense", amount, amount, date], ["income", amount, amount, date]]
    );
    assert_eq!(
        device
            .rows(&format!("SELECT id FROM records WHERE date = '{date}'"))
            .len(),
        operations
    );
    let broken: Vec<_> = audit_run(&device.path)
        .unwrap()
        .into_iter()
        .filter(|finding| finding.severity == "error")
        .collect();
    assert!(broken.is_empty(), "{broken:?}");
}

/// Whichever line of the list is chosen, the transfer comes back whole.
#[test]
fn a_replaced_edit_of_a_transfer_comes_back_whole() {
    for line in 0..4 {
        let (a, b) = pair("transfer-restore");
        add_transfer(&a, "10");
        sync(&a, &b);
        edit_transfer(&a, "900", "2026-12-05");
        later();
        edit_transfer(&b, "700", "2026-12-07");
        sync(&a, &b);
        let listed = a.engine.conflicts().unwrap();
        assert_eq!(listed.len(), 4);
        a.engine.restore_conflict(listed[line].id).unwrap();
        assert!(a.engine.conflicts().unwrap().is_empty());
        sync(&a, &b);
        for device in [&a, &b] {
            assert_transfer(device, "900", "2026-12-05", 3);
        }
        assert_same_and_settled(&a, &b);
    }
}

/// A changed the sum, B the day: both stay, in the transfer and its operations.
#[test]
fn a_transfer_edited_on_two_devices_keeps_both_edits() {
    let (a, b) = pair("transfer-fields");
    add_transfer(&a, "10");
    sync(&a, &b);
    // The first edit of a transfer an earlier build journaled, without hashes.
    for device in [&a, &b] {
        device.sql(
            "UPDATE sync_entities SET fields = '' WHERE table_name = 'transfers'",
            &[],
        );
        device.sql("DELETE FROM sync_state WHERE key = 'transfers_hashed'", &[]);
        SyncEngine::attach(&device.path).unwrap();
    }
    edit_transfer(&a, "900", "2026-12-03");
    later();
    edit_transfer(&b, "500", "2026-12-10");
    sync(&a, &b);
    for device in [&a, &b] {
        assert_transfer(device, "900", "2026-12-10", 3);
        assert!(device.engine.conflicts().unwrap().is_empty());
    }
    assert_same_and_settled(&a, &b);
}

/// The commission alone could be merged: it goes with the transfer all the same.
#[test]
fn a_transfer_replaced_as_a_whole_takes_its_commission_along() {
    for a_is_later in [false, true] {
        let (a, b) = pair("transfer-commission");
        add_transfer(&a, "10");
        sync(&a, &b);
        let edit_a = || edit_transfer(&a, "900", "2026-12-10");
        let edit_b = || edit_transfer(&b, "700", "2026-12-03");
        if a_is_later {
            edit_b();
            later();
            edit_a();
        } else {
            edit_a();
            later();
            edit_b();
        }
        sync(&a, &b);
        let (amount, date) = if a_is_later {
            ("900", "2026-12-10")
        } else {
            ("700", "2026-12-03")
        };
        for device in [&a, &b] {
            assert_transfer(device, amount, date, 3);
        }
        assert_same_and_settled(&a, &b);
    }
}

/// An edit of a build that does not merge transfers.
fn edit_transfer_in_an_older_build(device: &Device, amount: &str, date: &str) {
    edit_transfer(device, amount, date);
    device.engine.ingest().unwrap();
    device.sql(
        "UPDATE sync_entities SET changed = '', fields = '' WHERE table_name = 'transfers'",
        &[],
    );
}

/// Its operations were merged (A changed the sum, B the day), the transfer was replaced.
#[test]
fn a_transfer_replaced_alone_takes_its_merged_operations_along() {
    let (a, b) = pair("transfer-merged");
    add_transfer(&a, "10");
    sync(&a, &b);
    edit_transfer_in_an_older_build(&a, "900", "2026-12-03");
    later();
    edit_transfer_in_an_older_build(&b, "500", "2026-12-10");
    sync(&a, &b);
    for device in [&a, &b] {
        assert_transfer(device, "500", "2026-12-10", 3);
    }
    assert_same_and_settled(&a, &b);
    let listed = a.engine.conflicts().unwrap();
    // The transfer, and its sides with it.
    assert_eq!(listed.len(), 3);
    a.engine.restore_conflict(listed[0].id).unwrap();
    sync(&a, &b);
    for device in [&a, &b] {
        assert_transfer(device, "900", "2026-12-03", 3);
    }
}

/// A moves the source to a wallet, B the target to the same one.
#[test]
fn a_transfer_never_ends_in_the_wallet_it_comes_from() {
    let (a, b) = pair("transfer-wallets");
    add_transfer(&a, "");
    add_wallet(&a, "Safe");
    sync(&a, &b);
    let moved = |device: &Device, from: &str, to: &str| {
        update_transfer(
            &device.path,
            transfer_id(device),
            &TransferUpdatePayload {
                from_wallet_id: wallet_id(device, from),
                to_wallet_id: wallet_id(device, to),
                date: "2026-12-03".to_owned(),
                amount: "500".to_owned(),
                currency: "KZT".to_owned(),
                note: String::new(),
            },
        )
        .unwrap();
    };
    moved(&a, "Safe", "Cash");
    later();
    moved(&b, "Card", "Safe");
    sync(&a, &b);
    for device in [&a, &b] {
        assert_eq!(
            device
                .rows("SELECT r.type, w.name FROM records r JOIN wallets w ON w.id = r.wallet_id"),
            [["expense", "Card"], ["income", "Safe"]]
        );
        assert_transfer(device, "500", "2026-12-03", 2);
    }
    assert_same_and_settled(&a, &b);
}

/// What a clock a year ahead leaves behind after any edit.
fn run_ahead(device: &Device) {
    let ahead = hlc::wall_ms() + 365 * 86_400_000;
    device.sql(
        "UPDATE sync_state SET value = ?1 WHERE key = 'hlc_ms'",
        &[&ahead.to_string()],
    );
}

#[test]
fn edits_made_with_a_clock_that_ran_ahead_arrive_once_it_is_right() {
    let (a, b) = pair("clock-ahead");
    let card = add_wallet(&a, "Card");
    let gone = add_record(&a, card, "50", "Gone", &[]);
    add_record(&a, card, "60", "Kept", &[]);
    sync(&a, &b);
    run_ahead(&a);
    delete_standalone_record(&a.path, gone).unwrap();
    add_record(&a, card, "100", "Food", &["trip"]);
    a.sql(
        "UPDATE records SET amount_original = 70 WHERE category = 'Kept'",
        &[],
    );
    sync(&a, &b);
    assert!(b.engine.pending_summary().unwrap().1 > 0);

    a.engine.clock_is_right().unwrap();
    assert!(!a.engine.stamps_run_ahead().unwrap());
    sync(&a, &b);
    for device in [&a, &b] {
        assert_eq!(
            device.rows("SELECT category, amount_original FROM records"),
            [["Food", "100"], ["Kept", "70"]]
        );
        assert!(device.engine.conflicts().unwrap().is_empty());
    }
    // The old versions do not wait for their day any more.
    assert_same_and_settled(&a, &b);

    // Later edits of both go on as usual.
    later();
    b.sql(
        "UPDATE records SET amount_original = 80 WHERE category = 'Kept'",
        &[],
    );
    sync(&a, &b);
    assert_eq!(
        a.rows("SELECT amount_original FROM records WHERE category = 'Kept'"),
        [["80"]]
    );
}

/// A clock less than a day ahead: the peers take such stamps, nothing to do.
#[test]
fn a_clock_a_little_ahead_is_left_alone() {
    let (a, _) = pair("clock-little");
    add_wallet(&a, "Card");
    a.engine.ingest().unwrap();
    let soon = (hlc::wall_ms() + 3_600_000).to_string();
    a.sql(
        "UPDATE sync_state SET value = ?1 WHERE key = 'hlc_ms'",
        &[&soon],
    );
    a.engine.clock_is_right().unwrap();
    assert_eq!(
        a.one("SELECT value FROM sync_state WHERE key = 'hlc_ms'"),
        [soon]
    );
}

#[test]
fn an_edit_of_a_transfer_deleted_elsewhere_comes_back_whole() {
    for all in [false, true] {
        let (a, b) = pair("transfer-deleted");
        add_transfer(&a, "");
        sync(&a, &b);
        edit_transfer(&a, "900", "2026-12-03");
        later();
        delete_transfer(&b.path, transfer_id(&b)).unwrap();
        sync(&a, &b);
        assert!(a.rows("SELECT id FROM records").is_empty());
        let listed = a.engine.conflicts().unwrap();
        assert_eq!(listed.len(), 3);
        if all {
            assert_eq!(a.engine.restore_all_conflicts().unwrap(), (3, 0));
        } else {
            let operation = listed
                .iter()
                .find(|edit| edit.table_name == "records")
                .unwrap();
            a.engine.restore_conflict(operation.id).unwrap();
        }
        assert_eq!(a.engine.conflict_count().unwrap(), 0);
        sync(&a, &b);
        for device in [&a, &b] {
            assert_transfer(device, "900", "2026-12-03", 2);
        }
    }
}

/// Two edits in a row were replaced: the newest comes back, the older ones leave the list.
#[test]
fn all_replaced_edits_of_a_transfer_come_back_as_the_newest() {
    let (a, b) = pair("transfer-restore-all");
    add_transfer(&a, "");
    sync(&a, &b);
    for (mine, theirs) in [("900", "700"), ("950", "750")] {
        edit_transfer(&a, mine, "2026-12-03");
        later();
        edit_transfer(&b, theirs, "2026-12-03");
        sync(&a, &b);
        // Further apart than the entries of one edit are.
        std::thread::sleep(std::time::Duration::from_millis(2100));
    }
    assert_eq!(a.engine.conflict_count().unwrap(), 6);
    assert_eq!(a.engine.restore_all_conflicts().unwrap(), (3, 0));
    assert_eq!(a.engine.conflict_count().unwrap(), 0);
    sync(&a, &b);
    for device in [&a, &b] {
        assert_transfer(device, "950", "2026-12-03", 2);
    }
}

/// "Merge" sets the main wallet of this ledger aside: a goal goes on counting the same money.
#[test]
fn the_mark_of_a_goal_follows_the_main_wallet_set_aside() {
    let (a, b) = pair("goal-aside");
    a.sql("UPDATE wallets SET initial_balance = 9000, initial_balance_minor = 900000 WHERE system = 1", &[]);
    b.sql(
        "UPDATE wallets SET initial_balance = 500, initial_balance_minor = 50000 WHERE system = 1",
        &[],
    );
    let main: i64 = b.one("SELECT id FROM wallets WHERE system = 1")[0]
        .parse()
        .unwrap();
    let money = GoalMoney {
        wallet_ids: vec![main],
        asset_ids: vec![],
    };
    let draft = GoalDraft {
        title: "Trip",
        target_amount: "1000",
        currency: "KZT",
        target_date: None,
        note: "",
        money: Some(&money),
    };
    goal_add(&b.path, &draft, "2026-12-01").unwrap();
    assert!(b.engine.set_main_wallet_aside("Phone", None).unwrap());
    b.engine.join_existing_group().unwrap();
    sync(&a, &b);
    for device in [&a, &b] {
        assert_eq!(
            dashboard_payload(&device.path).unwrap().goals[0].current_amount_minor,
            50_000
        );
    }
}

#[test]
fn sync_starts_while_the_ledger_is_being_written() {
    let path = temp_dir("open-race").join("ledger.db").to_string_lossy().into_owned();
    initialize_database(&path).unwrap();
    SyncEngine::open(&path).unwrap();
    let (stop, stopped) = std::sync::mpsc::channel::<()>();
    let writer = {
        let path = path.clone();
        std::thread::spawn(move || {
            let mut conn = Connection::open(&path).unwrap();
            conn.busy_timeout(std::time::Duration::from_secs(10)).unwrap();
            let pause = std::time::Duration::from_millis(15);
            let mut number = 0;
            while stopped.recv_timeout(pause) == Err(std::sync::mpsc::RecvTimeoutError::Timeout) {
                let tx = conn
                    .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
                    .unwrap();
                tx.execute(
                    "INSERT INTO tags (name, color) VALUES (?1, '#112233')",
                    [format!("tag {number}")],
                )
                .unwrap();
                tx.commit().unwrap();
                number += 1;
            }
        })
    };
    let failed: Vec<String> = (0..40)
        .filter_map(|_| SyncEngine::open(&path).err())
        .map(|error| error.to_string())
        .collect();
    stop.send(()).unwrap();
    writer.join().unwrap();
    assert!(failed.is_empty(), "{failed:?}");
}
