//! What is synced and how rows map to change payloads.

use serde_json::Value;
use uuid::Uuid;

/// The format of change payloads.
///
/// Raise it with every new synced table or changed meaning of a field: a build
/// with a lower number then pauses sync and asks for an update, instead of
/// silently passing over what it does not know. Edits wait on both sides.
///
/// This is the highest one this build reads. A row goes out with the lowest
/// that tells all of it (`SyncEngine::encode`), so an older build is stopped
/// only once somebody uses what it does not know:
///
/// * 2: `goal_sources`, the wallets and assets chosen for a goal.
///
/// A device that enters a group says it as `reads`, and one that lets it in
/// refuses when its ledger needs more: a whole ledger would be on its way
/// before the older build could say so.
pub const PAYLOAD_VERSION: i64 = 2;

/// What a device said it reads. The builds before the question, 3.0.0-beta.2
/// with `goal_sources` among them, say nothing and count as the first one.
pub fn said_to_read(reads: Option<&Value>) -> i64 {
    reads.and_then(Value::as_i64).unwrap_or(1)
}

/// Fixed namespace for deterministic (UUIDv5) identities of natural keys.
pub const NAMESPACE: Uuid = Uuid::from_u128(0x6f1d3a52_6c1e_4f0e_9a51_1a3d0e5b7c21);

/// Rows without identity of their own, shipped inside the parent payload.
#[derive(Debug)]
pub struct ChildSpec {
    pub table: &'static str,
    /// Column in the child that points at the parent.
    pub parent_column: &'static str,
    /// Parent column it points at (`id` or a natural key).
    pub parent_key: &'static str,
    /// Child column -> referenced table.
    pub fks: &'static [(&'static str, &'static str)],
    /// The payload version that brought the table. An older build leaves the
    /// table out of what it sends, which is no wish to empty it.
    pub since: i64,
    pub target_deleted: TargetDeleted,
}

/// What a child row does when it points at something deleted here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetDeleted {
    /// It keeps its parent waiting.
    Waits,
    /// It goes with the target, or the parent would wait for what never comes
    /// back.
    Goes,
    /// The same, but only once the feed is read to its end: the same tag may
    /// have been made again and be on a later page.
    GoesAtEnd,
}

#[derive(Debug, Clone, Copy)]
pub enum Expected {
    Int(i64),
    Text(&'static str),
}

impl Expected {
    fn matches(self, value: Option<&Value>) -> bool {
        match (self, value) {
            (Expected::Int(expected), Some(Value::Number(number))) => {
                number.as_i64() == Some(expected)
            }
            (Expected::Text(expected), Some(Value::String(text))) => text == expected,
            _ => false,
        }
    }
}

#[derive(Debug)]
pub struct TableSpec {
    pub name: &'static str,
    /// Local primary key.
    pub key: &'static str,
    /// Column -> referenced table; travels as the referenced row's uuid.
    pub fks: &'static [(&'static str, &'static str)],
    pub children: &'static [ChildSpec],
    /// References of `fks` that become empty when their target is deleted, as
    /// the ledger itself does on the device that deletes it. Like
    /// [`TargetDeleted::GoesAtEnd`], at the end of a feed.
    pub outlives: &'static [&'static str],
    /// References whose deleted target takes the row with it, at that end too.
    pub goes_with: &'static [&'static str],
    /// Columns whose values identify the same logical row on every device.
    pub natural_key: &'static [&'static str],
    /// The natural key applies only to rows matching this filter.
    pub natural_filter: &'static [(&'static str, Expected)],
    /// A UNIQUE constraint makes two rows with the same natural key impossible:
    /// a peer's row with another uuid is merged into the local one (smaller
    /// uuid wins). Without it (records) rows are never merged by content, so
    /// identical-looking records keep their multiplicity.
    pub merge_duplicates: bool,
    /// Two versions made from the same one that changed different fields
    /// (one the amount, the other the category) are merged field by field
    /// instead of one replacing the other.
    pub merge_fields: bool,
}

const fn table(name: &'static str) -> TableSpec {
    TableSpec {
        name,
        key: "id",
        fks: &[],
        children: &[],
        outlives: &[],
        goes_with: &[],
        natural_key: &[],
        natural_filter: &[],
        merge_duplicates: false,
        merge_fields: false,
    }
}

/// What the user decided about each planned auto-payment (`storage`,
/// `mandatory_confirm`). The engine applies it with rules of its own.
pub const DECISIONS: &str = "mandatory_decisions";

/// Parents first: upserts are applied in this order, deletes in reverse.
pub static TABLES: &[TableSpec] = &[
    TableSpec {
        natural_key: &["system"],
        natural_filter: &[("system", Expected::Int(1))],
        ..table("wallets")
    },
    TableSpec {
        natural_key: &["name"],
        merge_duplicates: true,
        ..table("tags")
    },
    table("debts"),
    table("assets"),
    TableSpec {
        children: &[ChildSpec {
            table: "goal_sources",
            parent_column: "goal_id",
            parent_key: "id",
            fks: &[("wallet_id", "wallets"), ("asset_id", "assets")],
            since: 2,
            target_deleted: TargetDeleted::Goes,
        }],
        ..table("goals")
    },
    table("budgets"),
    TableSpec {
        natural_key: &["name"],
        merge_duplicates: true,
        ..table("distribution_items")
    },
    TableSpec {
        fks: &[("item_id", "distribution_items")],
        natural_key: &["item_id", "name"],
        merge_duplicates: true,
        ..table("distribution_subitems")
    },
    TableSpec {
        key: "month",
        natural_key: &["month"],
        merge_duplicates: true,
        children: &[ChildSpec {
            table: "distribution_snapshot_values",
            parent_column: "snapshot_month",
            parent_key: "month",
            fks: &[],
            since: 1,
            target_deleted: TargetDeleted::Waits,
        }],
        ..table("distribution_snapshots")
    },
    TableSpec {
        fks: &[("from_wallet_id", "wallets"), ("to_wallet_id", "wallets")],
        // As its operations are; what still differs then is settled by
        // `SyncEngine::settle_transfers`.
        merge_fields: true,
        ..table("transfers")
    },
    TableSpec {
        fks: &[
            ("wallet_id", "wallets"),
            ("transfer_id", "transfers"),
            ("related_debt_id", "debts"),
        ],
        children: &[ChildSpec {
            table: "record_tags",
            parent_column: "record_id",
            parent_key: "id",
            fks: &[("tag_id", "tags")],
            since: 1,
            target_deleted: TargetDeleted::GoesAtEnd,
        }],
        outlives: &["related_debt_id"],
        // Mandatory auto-payments are generated on every device: the same
        // template and date must end up as one record (the key matches the
        // storage's own "already generated" check).
        natural_key: &["type", "wallet_id", "category", "note", "period", "date"],
        natural_filter: &[("type", Expected::Text("mandatory_expense"))],
        merge_fields: true,
        ..table("records")
    },
    TableSpec {
        fks: &[("debt_id", "debts"), ("record_id", "records")],
        goes_with: &["debt_id"],
        ..table("debt_payments")
    },
    TableSpec {
        fks: &[("wallet_id", "wallets")],
        ..table("mandatory_expenses")
    },
    TableSpec {
        // One decision per template and planned date on all devices.
        fks: &[
            ("template_id", "mandatory_expenses"),
            ("record_id", "records"),
        ],
        natural_key: &["template_id", "planned_date"],
        merge_duplicates: true,
        ..table(DECISIONS)
    },
    TableSpec {
        fks: &[("asset_id", "assets")],
        natural_key: &["asset_id", "snapshot_date"],
        merge_duplicates: true,
        ..table("asset_snapshots")
    },
];

pub fn spec(name: &str) -> Option<&'static TableSpec> {
    TABLES.iter().find(|spec| spec.name == name)
}

pub fn order(name: &str) -> usize {
    TABLES
        .iter()
        .position(|spec| spec.name == name)
        .unwrap_or(TABLES.len())
}

fn natural_part(column: &str, value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(text)) if column == "name" => text.trim().to_lowercase(),
        Some(Value::String(text)) => text.clone(),
        Some(other) => other.to_string(),
    }
}

/// Deterministic uuid for rows with a natural key, else `None`.
/// `fields` holds payload values: foreign keys are already uuids.
pub fn natural_uuid(spec: &TableSpec, fields: &serde_json::Map<String, Value>) -> Option<String> {
    if spec.natural_key.is_empty() {
        return None;
    }
    if !spec
        .natural_filter
        .iter()
        .all(|(column, expected)| expected.matches(fields.get(*column)))
    {
        return None;
    }
    let mut parts = vec![spec.name.to_owned()];
    parts.extend(
        spec.natural_key
            .iter()
            .map(|column| natural_part(column, fields.get(*column))),
    );
    Some(Uuid::new_v5(&NAMESPACE, parts.join("\u{1f}").as_bytes()).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn natural_uuid_is_stable_and_filtered() {
        let wallets = spec("wallets").unwrap();
        let system = json!({"system": 1, "name": "Main"});
        let other = json!({"system": 0, "name": "Main"});
        let first = natural_uuid(wallets, system.as_object().unwrap()).unwrap();
        assert_eq!(
            Some(first),
            natural_uuid(wallets, json!({"system": 1}).as_object().unwrap())
        );
        assert_eq!(natural_uuid(wallets, other.as_object().unwrap()), None);

        let tags = spec("tags").unwrap();
        assert_eq!(
            natural_uuid(tags, json!({"name": " Food "}).as_object().unwrap()),
            natural_uuid(tags, json!({"name": "food"}).as_object().unwrap())
        );
    }

    #[test]
    fn parents_come_before_children() {
        assert!(order("wallets") < order("transfers"));
        assert!(order("transfers") < order("records"));
        assert!(order("records") < order("debt_payments"));
        assert!(order("debts") < order("records"));
        assert!(order("records") < order(DECISIONS));
        assert!(order("mandatory_expenses") < order(DECISIONS));
    }
}
