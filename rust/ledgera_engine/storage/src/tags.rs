//! Tags: names, colors, metrics, suggestions for categories and notes.

use super::*;

pub fn tag_names(db_path: &str) -> StorageResult<Vec<String>> {
    let conn = open_sqlite_connection(db_path)?;
    let mut stmt = conn
        .prepare("SELECT name FROM tags ORDER BY usage_count DESC, name COLLATE NOCASE, name")
        .map_err(sqlite_err)?;
    let rows = stmt
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(sqlite_err)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(sqlite_err)
}

pub fn tag_color_rows(db_path: &str) -> StorageResult<Vec<TagColorRow>> {
    let conn = open_sqlite_connection(db_path)?;
    let mut stmt = conn
        .prepare(
            "SELECT name, COALESCE(color, '')
             FROM tags
             ORDER BY usage_count DESC, name COLLATE NOCASE, name",
        )
        .map_err(sqlite_err)?;
    let rows = stmt
        .query_map([], |row| {
            Ok(TagColorRow {
                name: row.get(0)?,
                color: row.get(1)?,
            })
        })
        .map_err(sqlite_err)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(sqlite_err)
}

pub(crate) fn tag_color_assignments_in_tx(
    tx: &rusqlite::Transaction<'_>,
) -> StorageResult<Vec<TagColorAssignment>> {
    let mut stmt = tx
        .prepare("SELECT name, COALESCE(color, '') FROM tags ORDER BY id")
        .map_err(sqlite_err)?;
    let rows = stmt
        .query_map([], |row| {
            Ok(TagColorAssignment {
                name: row.get(0)?,
                color: row.get(1)?,
            })
        })
        .map_err(sqlite_err)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(sqlite_err)
}

pub fn tag_color_palette() -> Vec<String> {
    TAG_PALETTE
        .iter()
        .map(|color| (*color).to_owned())
        .collect()
}

pub fn normalize_tag_colors(db_path: &str) -> StorageResult<()> {
    write_unit::write(db_path, |tx| {
        normalize_tag_colors_in_tx(tx)?;
        Ok(())
    })?;
    Ok(())
}

pub fn distinct_record_categories(db_path: &str, record_type: &str) -> StorageResult<Vec<String>> {
    let conn = open_sqlite_connection(db_path)?;
    let normalized_type = record_type.trim().to_lowercase();
    if normalized_type != "income"
        && normalized_type != "expense"
        && normalized_type != "mandatory_expense"
    {
        return Err("record_type must be income, expense, or mandatory_expense".to_owned());
    }
    let mut stmt = conn
        .prepare(
            "SELECT DISTINCT TRIM(category) AS category
             FROM records
             WHERE type = ?1
               AND TRIM(category) <> ''
               AND transfer_id IS NULL
               AND related_debt_id IS NULL
             ORDER BY category COLLATE NOCASE, category
             LIMIT 200",
        )
        .map_err(sqlite_err)?;
    let rows = stmt
        .query_map([normalized_type.as_str()], |row| row.get::<_, String>(0))
        .map_err(sqlite_err)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(sqlite_err)
}

pub fn operation_suggestions(db_path: &str) -> StorageResult<OperationSuggestions> {
    Ok(OperationSuggestions {
        tags: tag_names(db_path)?,
        income_categories: distinct_record_categories(db_path, "income")?,
        expense_categories: distinct_record_categories(db_path, "expense")?,
        notes: distinct_record_notes(db_path, None)?,
        income_notes: distinct_record_notes(db_path, Some("income"))?,
        expense_notes: distinct_record_notes(db_path, Some("expense"))?,
    })
}

pub fn distinct_record_notes(
    db_path: &str,
    record_type: Option<&str>,
) -> StorageResult<Vec<String>> {
    let conn = open_sqlite_connection(db_path)?;
    let normalized_type = record_type
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_lowercase);
    if let Some(record_type) = normalized_type.as_deref()
        && record_type != "income" && record_type != "expense" {
            return Err("record_type must be income or expense".to_owned());
        }

    let sql = if normalized_type.is_some() {
        "SELECT DISTINCT TRIM(note) AS note
         FROM records
         WHERE (type = ?1 OR (?1 = 'expense' AND type = 'mandatory_expense'))
           AND transfer_id IS NULL
           AND related_debt_id IS NULL
           AND TRIM(note) <> ''
           AND TRIM(note) NOT GLOB '[[]transfer:[0-9]*]'
         ORDER BY note COLLATE NOCASE, note"
    } else {
        "SELECT note
         FROM (
             SELECT DISTINCT TRIM(note) AS note
             FROM records
             WHERE type IN ('income', 'expense', 'mandatory_expense')
               AND transfer_id IS NULL
               AND related_debt_id IS NULL
               AND TRIM(note) <> ''
               AND TRIM(note) NOT GLOB '[[]transfer:[0-9]*]'
             UNION
             SELECT DISTINCT TRIM(note) AS note
             FROM transfers
             WHERE TRIM(note) <> ''
         )
         ORDER BY note COLLATE NOCASE, note"
    };

    let mut stmt = conn.prepare(sql).map_err(sqlite_err)?;
    let rows = if let Some(record_type) = normalized_type.as_deref() {
        stmt.query_map([record_type], |row| row.get::<_, String>(0))
            .map_err(sqlite_err)?
            .collect::<Result<Vec<_>, _>>()
    } else {
        stmt.query_map([], |row| row.get::<_, String>(0))
            .map_err(sqlite_err)?
            .collect::<Result<Vec<_>, _>>()
    };
    rows.map_err(sqlite_err)
}

pub(crate) fn replace_record_tags_in_tx(
    tx: &rusqlite::Transaction<'_>,
    record_id: i64,
    tags: &[String],
    tag_colors: &[TagColorAssignment],
) -> StorageResult<()> {
    if let Some(invalid) = numeric_only_tag_names(tags).first() {
        return Err(format!(
            "Invalid tag: tags must not contain numbers only (\"{invalid}\")"
        ));
    }
    tx.execute("DELETE FROM record_tags WHERE record_id = ?1", [record_id])
        .map_err(sqlite_err)?;
    for tag_name in normalize_tag_names(tags) {
        let tag_id = ensure_tag_id_in_tx(tx, &tag_name, tag_colors)?;
        tx.execute(
            "INSERT OR IGNORE INTO record_tags (record_id, tag_id) VALUES (?1, ?2)",
            (record_id, tag_id),
        )
        .map_err(sqlite_err)?;
    }
    refresh_tag_metrics_in_tx(tx)?;
    prune_orphan_tags_in_tx(tx)?;
    Ok(())
}

pub(crate) fn ensure_tag_id_in_tx(
    tx: &rusqlite::Transaction<'_>,
    name: &str,
    tag_colors: &[TagColorAssignment],
) -> StorageResult<i64> {
    let normalized = normalize_tag_name(name);
    if normalized.is_empty() {
        return Err("Tag name must not be empty".to_owned());
    }
    let existing = tx
        .query_row(
            "SELECT id, name FROM tags WHERE lower(name) = lower(?1) LIMIT 1",
            [normalized.as_str()],
            |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?)),
        )
        .optional()
        .map_err(sqlite_err)?;
    if let Some((tag_id, stored_name)) = existing {
        if stored_name != normalized {
            tx.execute(
                "UPDATE tags SET name = ?1 WHERE id = ?2",
                (normalized.as_str(), tag_id),
            )
            .map_err(sqlite_err)?;
        }
        let requested_color = requested_tag_color(tag_colors, &normalized)?;
        if let Some(color) = requested_color {
            validate_tag_color_assignment(tx, &normalized, &color)?;
            tx.execute(
                "UPDATE tags SET color = ?1 WHERE id = ?2",
                (color.as_str(), tag_id),
            )
            .map_err(sqlite_err)?;
        } else {
            let color = ensure_existing_tag_color_in_tx(tx, tag_id)?;
            if color.is_empty() {
                let color = first_free_tag_color_in_tx(tx)?;
                tx.execute(
                    "UPDATE tags SET color = ?1 WHERE id = ?2",
                    (color.as_str(), tag_id),
                )
                .map_err(sqlite_err)?;
            }
        }
        return Ok(tag_id);
    }

    let color = match requested_tag_color(tag_colors, &normalized)? {
        Some(color) => color,
        None => first_free_tag_color_in_tx(tx)?,
    };
    validate_tag_color_assignment(tx, &normalized, &color)?;
    tx.execute(
        "INSERT INTO tags (name, color, usage_count, last_used_at) VALUES (?1, ?2, 0, '')",
        (normalized.as_str(), color.as_str()),
    )
    .map_err(sqlite_err)?;
    Ok(tx.last_insert_rowid())
}

pub(crate) fn requested_tag_color(
    assignments: &[TagColorAssignment],
    name: &str,
) -> StorageResult<Option<String>> {
    let matches: Vec<&TagColorAssignment> = assignments
        .iter()
        .filter(|assignment| normalize_tag_name(&assignment.name) == name)
        .collect();
    if matches.len() > 1 {
        return Err(format!("Duplicate color assignment for tag: {name}"));
    }
    matches
        .first()
        .map(|assignment| {
            let color = assignment.color.trim().to_lowercase();
            if !is_valid_tag_color(&color) {
                return Err(format!("Unsupported tag color: {}", assignment.color));
            }
            Ok(color)
        })
        .transpose()
}

pub(crate) fn ensure_existing_tag_color_in_tx(
    tx: &rusqlite::Transaction<'_>,
    tag_id: i64,
) -> StorageResult<String> {
    tx.query_row(
        "SELECT COALESCE(color, '') FROM tags WHERE id = ?1",
        [tag_id],
        |row| row.get::<_, String>(0),
    )
    .map_err(sqlite_err)
}

pub(crate) fn first_free_tag_color_in_tx(tx: &rusqlite::Transaction<'_>) -> StorageResult<String> {
    let mut statement = tx
        .prepare("SELECT color FROM tags WHERE color IS NOT NULL AND color <> ''")
        .map_err(sqlite_err)?;
    let used: HashSet<String> = statement
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(sqlite_err)?
        .collect::<Result<HashSet<_>, _>>()
        .map_err(sqlite_err)?;
    Ok(TAG_PALETTE
        .iter()
        .find(|color| !used.contains(**color))
        .unwrap_or(&NO_COLOR)
        .to_string())
}

pub(crate) fn validate_tag_color_assignment(
    tx: &rusqlite::Transaction<'_>,
    name: &str,
    color: &str,
) -> StorageResult<()> {
    if !is_valid_tag_color(color) {
        return Err(format!("Unsupported tag color: {color}"));
    }
    if color.is_empty() {
        return Ok(());
    }
    let conflict = tx
        .query_row(
            "SELECT name FROM tags WHERE lower(color) = lower(?1) AND lower(name) <> lower(?2) LIMIT 1",
            (color, name),
            |row| row.get::<_, String>(0),
        )
        .optional()
        .map_err(sqlite_err)?;
    if let Some(conflict) = conflict {
        return Err(format!(
            "Tag color {color} is already assigned to {conflict}"
        ));
    }
    Ok(())
}

pub(crate) fn normalize_tag_colors_in_tx(tx: &rusqlite::Transaction<'_>) -> StorageResult<()> {
    let mut statement = tx
        .prepare("SELECT id, color FROM tags ORDER BY id")
        .map_err(sqlite_err)?;
    let rows = statement
        .query_map([], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(sqlite_err)?;
    let rows = rows.collect::<Result<Vec<_>, _>>().map_err(sqlite_err)?;
    drop(statement);

    let mut used = HashSet::new();
    for (tag_id, stored_color) in rows {
        let normalized = stored_color.trim().to_lowercase();
        let keep = is_valid_tag_color(&normalized)
            && (normalized.is_empty() || used.insert(normalized.clone()));
        let color = if keep {
            normalized
        } else {
            let next = TAG_PALETTE
                .iter()
                .find(|candidate| !used.contains(**candidate))
                .unwrap_or(&NO_COLOR)
                .to_string();
            if !next.is_empty() {
                used.insert(next.clone());
            }
            next
        };
        if color != stored_color {
            tx.execute("UPDATE tags SET color = ?1 WHERE id = ?2", (color, tag_id))
                .map_err(sqlite_err)?;
        }
    }
    Ok(())
}

pub(crate) fn refresh_tag_metrics_in_tx(tx: &rusqlite::Transaction<'_>) -> StorageResult<()> {
    tx.execute(
        "UPDATE tags
         SET usage_count = (
             SELECT COUNT(*) FROM record_tags WHERE record_tags.tag_id = tags.id
         ),
         last_used_at = COALESCE((
             SELECT MAX(records.date)
             FROM record_tags
             JOIN records ON records.id = record_tags.record_id
             WHERE record_tags.tag_id = tags.id
         ), '')",
        [],
    )
    .map_err(sqlite_err)?;
    Ok(())
}

pub(crate) fn prune_orphan_tags_in_tx(tx: &rusqlite::Transaction<'_>) -> StorageResult<()> {
    tx.execute(
        "DELETE FROM tags WHERE id NOT IN (SELECT DISTINCT tag_id FROM record_tags)",
        [],
    )
    .map_err(sqlite_err)?;
    Ok(())
}

pub(crate) fn normalize_tag_names(values: &[String]) -> Vec<String> {
    let mut normalized = Vec::new();
    for value in values {
        let name = normalize_tag_name(value);
        if name.is_empty() || normalized.contains(&name) {
            continue;
        }
        normalized.push(name);
        if normalized.len() >= 3 {
            break;
        }
    }
    normalized
}

pub(crate) fn is_tag_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric()
        || ('А'..='Я').contains(&ch)
        || ('а'..='я').contains(&ch)
        || EXTRA_CYRILLIC_TAG_LETTERS.contains(ch)
}

pub(crate) fn normalize_tag_name(value: &str) -> String {
    let stripped = value.trim().replace('#', "");
    let cleaned: String = stripped
        .chars()
        .filter(|ch| is_tag_char(*ch))
        .flat_map(char::to_lowercase)
        .collect();
    if cleaned.is_empty() || cleaned.chars().all(|ch| ch.is_ascii_digit()) {
        String::new()
    } else {
        cleaned
    }
}

pub(crate) fn numeric_only_tag_names(values: &[String]) -> Vec<String> {
    let mut invalid = Vec::new();
    for value in values {
        let stripped = value.trim().replace('#', "");
        let cleaned: String = stripped
            .chars()
            .filter(|ch| is_tag_char(*ch))
            .collect();
        if !cleaned.is_empty()
            && cleaned.chars().all(|ch| ch.is_ascii_digit())
            && !invalid.contains(&cleaned)
        {
            invalid.push(cleaned);
        }
    }
    invalid
}
