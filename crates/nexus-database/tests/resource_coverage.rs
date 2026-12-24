//! Opt-in coverage audit against an empty-personal-data public catalogue and a
//! downloaded WFCD all.json. Never read an installed user profile.
use nexus_domain::{acquisition, catalog::CatalogItem};
use sqlx::{
    Row,
    sqlite::{SqliteConnectOptions, SqlitePoolOptions},
};

#[tokio::test]
#[ignore = "requires NEXUS_PUBLIC_CATALOGUE and NEXUS_WFCD_DROPS paths to public inputs"]
async fn public_crafting_resource_coverage() -> anyhow::Result<()> {
    let path = std::env::var("NEXUS_PUBLIC_CATALOGUE")?;
    let drops = std::env::var("NEXUS_WFCD_DROPS")?;
    let db = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(
            SqliteConnectOptions::new()
                .filename(path)
                .read_only(true)
                .create_if_missing(false),
        )
        .await?;
    let private: i64=sqlx::query_scalar("SELECT (SELECT COUNT(*) FROM inventory)+(SELECT COUNT(*) FROM goals)+(SELECT COUNT(*) FROM mastery_records)+(SELECT COUNT(*) FROM foundry_jobs)+(SELECT COUNT(*) FROM local_builds)+(SELECT COUNT(*) FROM user_items)+(SELECT COUNT(*) FROM library_favorites)+(SELECT COUNT(*) FROM library_recent)")
        .fetch_one(&db).await?;
    assert_eq!(
        private, 0,
        "Only a public catalogue may be used for this audit"
    );
    let raw: serde_json::Value = serde_json::from_slice(&std::fs::read(drops)?)?;
    let index = acquisition::parse(&raw).expect("WFCD index schema");
    let required=sqlx::query("WITH requirements AS (SELECT DISTINCT json_extract(c.value,'$.uniqueName') id FROM items, json_each(items.data,'$.components') c WHERE active=1) SELECT i.* FROM requirements r JOIN items i ON i.id=r.id WHERE i.active=1")
        .fetch_all(&db).await?;
    let mut total = 0;
    let mut guidance_count = 0;
    let mut localized = 0;
    let mut embedded = 0;
    let mut published = 0;
    let mut numeric = 0;
    let mut any_coverage = 0;
    let mut gap = Vec::new();
    let mut known_recipe_only = 0;
    for row in required {
        let item = CatalogItem {
            id: row.get("id"),
            name: row.get("name"),
            name_ru: row.get("name_ru"),
            category: row.get("category"),
            description: row.get("description"),
            description_ru: row.get("description_ru"),
            data: serde_json::from_str(row.get("data"))?,
        };
        let resource_boundary = item.category == "Resources"
            || item.data["type"] == "Resource"
            || (item.id.starts_with("/Lotus/Types/Items/MiscItems/")
                && item.data["masterable"].as_bool() != Some(true));
        let has_recipe = item.data["components"]
            .as_array()
            .is_some_and(|a| !a.is_empty());
        // A default-plan leaf is an actual recipe ingredient and either a
        // resource boundary or a resource-like endpoint without a recipe.
        if !acquisition::is_resource(&item) || (!resource_boundary && has_recipe) {
            continue;
        }
        total += 1;
        let guide = acquisition::resource_guidance(&item);
        if guide.is_some() {
            guidance_count += 1;
        }
        if guide.as_ref().is_some_and(|g| g.russian.is_some()) {
            localized += 1;
        }
        let local = acquisition::sources(&item.data);
        if !local.is_empty() {
            embedded += 1;
        }
        let published_rows =
            acquisition::resource_lookup_key(&item).and_then(|key| index.get(&key));
        if published_rows.is_some_and(|r| !r.is_empty()) {
            published += 1;
        }
        if published_rows.is_some_and(|r| r.iter().any(|r| r.chance.is_some()))
            || local.iter().any(|r| r.chance.is_some())
        {
            numeric += 1;
        }
        if guide.is_some() || !local.is_empty() || published_rows.is_some_and(|r| !r.is_empty()) {
            any_coverage += 1;
        } else {
            if has_recipe {
                known_recipe_only += 1;
            }
            gap.push(format!(
                "{} [{}] {}",
                item.name,
                item.category,
                if has_recipe {
                    "recipe exists"
                } else {
                    "no recipe"
                }
            ));
        }
        if [
            "Neurodes",
            "Orokin Cell",
            "Gallium",
            "Ferrite",
            "Hexenon",
            "Pyrol",
            "Oxium",
            "Calda Toroid",
            "Entrati Lanthorn",
        ]
        .contains(&item.name.as_str())
        {
            println!(
                "EXAMPLE {}: game guidance {:?}; embedded {}; published rows {} (numeric {})",
                item.name,
                guide.as_ref().map(|g| &g.english),
                local.len(),
                published_rows.map_or(0, Vec::len),
                published_rows.map_or(0, |r| r.iter().filter(|r| r.chance.is_some()).count())
            );
        }
    }
    gap.sort();
    println!(
        "CRAFT_RESOURCE_AUDIT total={total} guidance={guidance_count} localized_guidance={localized} embedded={embedded} published={published} numeric={numeric} any_verified={any_coverage} gaps={} gaps_with_recipe={known_recipe_only}",
        gap.len()
    );
    println!("GAPS: {}", gap.join("; "));
    assert!(total > 100);
    assert!(guidance_count > 100);
    assert!(any_coverage > guidance_count);
    Ok(())
}
