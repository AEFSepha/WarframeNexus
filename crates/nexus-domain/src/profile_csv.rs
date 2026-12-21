//! Nexus inventory CSV. Stable IDs are the key; names are informational only.
use crate::profile::{Identity, Owned, Profile, validate};
use std::collections::BTreeMap;
pub const HEADER: [&str; 10] = [
    "item_id",
    "name",
    "category",
    "rank",
    "quantity",
    "mastered",
    "locked",
    "blueprint",
    "build_status",
    "notes",
];

pub fn export(profile: &Profile) -> Result<String, String> {
    validate(profile).map_err(str::to_string)?;
    fn row(fields: &[String], out: &mut String) {
        for (i, field) in fields.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push('"');
            out.push_str(&field.replace('"', "\"\""));
            out.push('"');
        }
        out.push_str("\r\n");
    }
    let mut out = String::from("\u{feff}");
    row(&HEADER.map(str::to_string), &mut out);
    let names: BTreeMap<_, _> = profile
        .identities
        .iter()
        .map(|i| (i.id.as_str(), i))
        .collect();
    for i in &profile.inventory {
        let identity = names[i.item_id.as_str()];
        row(
            &[
                i.item_id.clone(),
                identity.name.clone(),
                identity.category.clone(),
                i.rank.to_string(),
                i.quantity.to_string(),
                i.mastered.to_string(),
                i.locked.to_string(),
                i.blueprint.to_string(),
                i.build_status.clone(),
                i.notes.clone(),
            ],
            &mut out,
        );
    }
    Ok(out)
}

// Quoted delimiters/newlines and doubled quotes are supported. Malformed quotes
// are rejected instead of silently shifting columns. Limit allocations per record.
fn records(text: &str) -> Result<Vec<Vec<String>>, String> {
    if text.len() > 32 * 1024 * 1024 {
        return Err("CSV больше 32 МиБ".into());
    }
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut chars = text.chars().peekable();
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut closed = false;
    // Select delimiter from the header, outside quotes.
    let mut in_quotes = false;
    let mut delimiter = ',';
    for c in text.chars() {
        if c == '"' {
            in_quotes = !in_quotes;
        }
        if !in_quotes && c == ';' {
            delimiter = ';';
            break;
        }
        if !in_quotes && (c == ',' || c == '\r' || c == '\n') {
            break;
        }
    }
    while let Some(c) = chars.next() {
        if quoted {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    quoted = false;
                    closed = true;
                }
            } else {
                field.push(c);
            }
        } else if c == delimiter || c == '\r' || c == '\n' {
            row.push(std::mem::take(&mut field));
            closed = false;
            if row.len() > 10 {
                return Err(format!("Запись {}: слишком много столбцов", rows.len() + 1));
            }
            if c != delimiter {
                if c == '\r' && chars.peek() == Some(&'\n') {
                    chars.next();
                }
                if row.len() != 1 || !row[0].is_empty() {
                    rows.push(std::mem::take(&mut row));
                } else {
                    row.clear();
                }
                if rows.len() > 100_001 {
                    return Err("Больше 100000 записей".into());
                }
            }
        } else if c == '"' && field.is_empty() && !closed {
            quoted = true;
        } else if closed || c == '"' {
            return Err(format!("Запись {}: неверные кавычки", rows.len() + 1));
        } else {
            field.push(c);
        }
        if field.len() > 16384 {
            return Err(format!("Запись {}: слишком длинное поле", rows.len() + 1));
        }
    }
    if quoted {
        return Err("Незакрытые кавычки CSV".into());
    }
    if closed || !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    Ok(rows)
}

pub fn parse(text: &str) -> Result<Profile, String> {
    let rows = records(text)?;
    let header = rows.first().ok_or("CSV пуст")?;
    if header.len() != HEADER.len() {
        return Err("Нужны все 10 столбцов CSV: item_id,name,category,rank,quantity,mastered,locked,blueprint,build_status,notes".into());
    }
    let mut columns = BTreeMap::new();
    for (n, h) in header.iter().enumerate() {
        if !HEADER.contains(&h.as_str()) || columns.insert(h.as_str(), n).is_some() {
            return Err(format!("Неизвестный или повторный столбец: {h}"));
        }
    }
    let mut profile = Profile::default();
    let mut identities = BTreeMap::new();
    for (index, row) in rows.iter().enumerate().skip(1) {
        let err = |message: &str| format!("Запись {}: {message}", index + 1);
        if row.len() != 10 {
            return Err(err("должно быть 10 столбцов"));
        }
        let get = |key| row[columns[key]].as_str();
        let number = |key| {
            get(key)
                .parse::<u64>()
                .map_err(|_| err(&format!("{key}: нужно целое неотрицательное число")))
        };
        let flag = |key| match get(key) {
            "true" | "1" => Ok(true),
            "false" | "0" => Ok(false),
            _ => Err(err(&format!("{key}: нужно true/false или 1/0"))),
        };
        let id = get("item_id").to_string();
        let identity = Identity {
            id: id.clone(),
            name: get("name").into(),
            category: get("category").into(),
        };
        identities.entry(id.clone()).or_insert(identity);
        profile.inventory.push(Owned {
            item_id: id,
            rank: u32::try_from(number("rank")?).map_err(|_| err("слишком большой ранг"))?,
            quantity: number("quantity")?,
            mastered: flag("mastered")?,
            locked: flag("locked")?,
            blueprint: flag("blueprint")?,
            build_status: get("build_status").into(),
            notes: get("notes").into(),
        });
    }
    profile.identities = identities.into_values().collect();
    validate(&profile).map_err(str::to_string)?;
    Ok(profile)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn roundtrip_unicode_quotes_multiline_and_metadata() {
        let mut p = Profile::default();
        p.identities.push(Identity {
            id: "/Lotus/test".into(),
            name: "Тест, \"имя\"".into(),
            category: "Misc".into(),
        });
        p.inventory.push(Owned {
            item_id: "/Lotus/test".into(),
            rank: 30,
            quantity: 4,
            mastered: true,
            locked: true,
            blueprint: true,
            build_status: "building".into(),
            notes: "Первая; строка\r\nВторая, \"строка\"".into(),
        });
        let csv = export(&p).unwrap();
        let decoded = parse(&csv).unwrap();
        assert_eq!(decoded.inventory, p.inventory);
        assert_eq!(decoded.identities[0].name, p.identities[0].name);
    }
    #[test]
    fn semicolon_and_rejections_are_strict() {
        let header = HEADER.join(";");
        let row = "/id;Имя;Misc;0;2;1;0;false;none;Заметка";
        let csv = format!("{header}\r\n{row}");
        assert_eq!(parse(&csv).unwrap().inventory[0].quantity, 2);
        for invalid in [
            csv.replace(";2;", ";-1;"),
            csv.replace(";1;0;", ";yes;0;"),
            format!("{csv}\n{row}"),
            csv.replace(";none;", ";finished;"),
            csv.replace(";Заметка", ";\"unclosed"),
            csv.replace(";Заметка", ";\"bad\"x"),
            csv.replace("name;category", "name;name"),
            csv.replace(";0;2;", ";1001;2;"),
        ] {
            assert!(parse(&invalid).is_err(), "accepted {invalid}");
        }
        assert!(parse("").is_err());
        assert!(parse(&format!("{}\n{}", HEADER.join(","), "x".repeat(16385))).is_err());
    }
}
