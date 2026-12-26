//! Exact recipe identities from the DE public manifest. Cached WFCD data retains
//! its own freshness; the pinned manifest's provenance is distinct.
use nexus_domain::catalog::CatalogItem;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) const SOURCE: &str = "https://content.warframe.com/PublicExport/Manifest/ExportRecipes_en.json!00_pMwi+8-0wKYeOrAXqp72qw";
const VERSION: &str = "998e6cb0bd1cf5f8e9c1ff9f85292f33483523432b679fc60daee6a97f0b0eff";
const PINNED: &str = include_str!("official_recipes.json");
const SAGEK_RESULT: &str = "/Lotus/Types/Recipes/Weapons/WeaponParts/SagekPrimeBarrel";
const SAGEK_CANONICAL: &str = "/Lotus/Types/Recipes/Weapons/WeaponParts/SagekPrimeBarrelBlueprint";
const SAGEK_HISTORIC: &str = "/Lotus/Types/Recipes/Weapons/WeaponParts/SagekPrimeStockBlueprint";
const SAGEK_REWARD: &str = "Sagek Prime Barrel Blueprint";

/// The two exact DE recipes have identical output and every formula field.
/// Only the Barrel label has verified drop evidence. No generic name- or
/// formula-based merging; this is a single audit-proven historical alias.
fn sagek_alias<'a>(
    output: &str,
    variants: &[&'a Value],
    items: &BTreeMap<String, CatalogItem>,
) -> Option<&'a Value> {
    if output != SAGEK_RESULT || variants.len() != 2 {
        return None;
    }
    let canonical = variants
        .iter()
        .copied()
        .find(|r| r["uniqueName"] == SAGEK_CANONICAL)?;
    let historical = variants
        .iter()
        .copied()
        .find(|r| r["uniqueName"] == SAGEK_HISTORIC)?;
    let mut a = canonical.as_object()?.clone();
    let mut b = historical.as_object()?.clone();
    a.remove("uniqueName");
    b.remove("uniqueName");
    if a != b {
        return None;
    }
    let rows = |id: &str| {
        items
            .get(id)
            .and_then(|i| i.data["drops"].as_array())
            .into_iter()
            .flatten()
    };
    if rows(SAGEK_HISTORIC).any(|d| d["type"].as_str() != Some(SAGEK_REWARD)) {
        return None;
    }
    rows(output)
        .chain(rows(SAGEK_CANONICAL))
        .chain(rows(SAGEK_HISTORIC))
        .any(|d| d["type"].as_str() == Some(SAGEK_REWARD))
        .then_some(canonical)
}

fn qualify(item: &CatalogItem, parents: &BTreeMap<String, (String, String)>) -> (String, String) {
    let mut names = item.data["parentUniqueNames"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter_map(|id| parents.get(id));
    if let Some((en, ru)) = names.next()
        && names.next().is_none()
    {
        return (
            if item.name.starts_with(en.as_str()) {
                item.name.clone()
            } else {
                format!("{en} {}", item.name)
            },
            if ru.is_empty() || item.name_ru.is_empty() {
                String::new()
            } else if item.name_ru.starts_with(ru.as_str()) {
                item.name_ru.clone()
            } else {
                format!("{ru} — {}", item.name_ru)
            },
        );
    }
    (item.name.clone(), item.name_ru.clone())
}

/// Returns only changed identities. Duplicate result recipes are not flattened
/// into a fictional single recipe. A WFCD explicit matching blueprint chooses
/// that alternative, otherwise show the exact alternatives (read-only).
pub(crate) fn merge(
    items: &mut BTreeMap<String, CatalogItem>,
    manifest: &Value,
) -> BTreeSet<String> {
    let mut changed = BTreeSet::new();
    let labels: BTreeMap<_, _> = items
        .iter()
        .map(|(id, i)| (id.clone(), (i.name.clone(), i.name_ru.clone())))
        .collect();
    let mut groups = BTreeMap::<&str, Vec<&Value>>::new();
    for r in manifest["ExportRecipes"].as_array().into_iter().flatten() {
        let (Some(id), Some(output)) = (r["uniqueName"].as_str(), r["resultType"].as_str()) else {
            continue;
        };
        if id == output
            || !id.starts_with("/Lotus/")
            || !items.contains_key(output)
            || r["codexSecret"] == true
            || r["secretIngredients"]
                .as_array()
                .is_some_and(|s| !s.is_empty())
            || !r["ingredients"].as_array().is_some_and(|rows| {
                !rows.is_empty()
                    && rows.iter().all(|i| {
                        i["ItemType"]
                            .as_str()
                            .is_some_and(|id| id.starts_with("/Lotus/"))
                            && i["ItemCount"].as_u64().is_some_and(|v| v > 0)
                    })
            })
        {
            continue;
        }
        if !r["num"].as_u64().is_some_and(|n| n > 0)
            || r["buildTime"].as_u64().is_none()
            || r["buildPrice"].as_u64().is_none()
        {
            continue;
        }
        groups.entry(output).or_default().push(r);
    }
    for (output, mut variants) in groups {
        let Some(original) = items.get(output).cloned() else {
            continue;
        };
        let sagek = sagek_alias(output, &variants, items);
        if sagek.is_some() {
            variants.sort_by_key(|r| r["uniqueName"] != SAGEK_CANONICAL);
        }
        let selected = if let Some(canonical) = sagek {
            Some(canonical)
        } else if variants.len() == 1 {
            Some(variants[0])
        } else {
            let mut matching = variants.iter().copied().filter(|r| {
                original.data["components"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .any(|c| c["uniqueName"] == r["uniqueName"])
            });
            let first = matching.next();
            if matching.next().is_none() {
                first
            } else {
                None
            }
        };
        let (qualified_en, qualified_ru) = qualify(&original, &labels);
        let mut result = original.clone();
        result.data["_officialRecipeSource"] = SOURCE.into();
        result.data["_officialRecipeSnapshot"] = VERSION.into();
        let mut recipe_ids = Vec::new();
        for r in variants.iter().copied() {
            let id = r["uniqueName"].as_str().expect("validated ID");
            // Some recipes are for hidden/historical outputs. Only enrich a
            // pre-existing exact catalogue result; keep the manifest flags.
            let mut bp = items.get(id).cloned().unwrap_or_else(||CatalogItem{
                id:id.into(), name:format!("{qualified_en} Blueprint"), name_ru:if qualified_ru.is_empty(){String::new()}else{format!("{qualified_ru} (чертёж)")},
                category:"Components".into(), description:String::new(), description_ru:String::new(), data:json!({"uniqueName":id,"category":"Components","imageName":"blueprint.png","masterable":false})
            });
            // A recipe ID must not overwrite equipment with a distinct type.
            if bp.category != "Components" && bp.data["_recipeResultId"] != output {
                continue;
            }
            let mut parents = original.data["parentUniqueNames"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            if !parents.iter().any(|v| v == output) {
                parents.push(output.into());
            }
            if let Some(existing) = bp.data["parentUniqueNames"].as_array() {
                for parent in existing {
                    if !parents.contains(parent) {
                        parents.push(parent.clone());
                    }
                }
            }
            bp.data["parentUniqueNames"] = parents.into();
            bp.data["_recipeResultId"] = output.into();
            // Exact output-qualified labels help both public search and presentation;
            // leave the underlying WFCD names (especially generic Blueprint) intact.
            if variants.len() == 1 || (sagek.is_some() && id == SAGEK_CANONICAL) {
                bp.data["_officialRecipeLabelEn"] = format!("{qualified_en} Blueprint").into();
                if !qualified_ru.is_empty() {
                    bp.data["_officialRecipeLabelRu"] = format!("{qualified_ru} (чертёж)").into();
                }
            }
            bp.data["_officialRecipeSource"] = SOURCE.into();
            bp.data["_officialRecipeSnapshot"] = VERSION.into();
            bp.data["_officialRecipe"] = (*r).clone();
            if let Some(ducats) = r["primeSellingPrice"].as_u64() {
                bp.data["ducats"] = ducats.into();
            }
            // WFCD may attach blueprint drops/tradeability to the crafted part.
            // Move only rows explicitly naming the exact qualified blueprint.
            // Preserve all other sources on the result; don't claim live availability.
            if variants.len() == 1 || (sagek.is_some() && id == SAGEK_CANONICAL) {
                let expected = format!("{qualified_en} Blueprint");
                if let Some(rows) = result.data["drops"].as_array_mut() {
                    let mut moved = Vec::new();
                    rows.retain(|d| {
                        if d["type"].as_str() == Some(expected.as_str()) {
                            moved.push(d.clone());
                            false
                        } else {
                            true
                        }
                    });
                    if !moved.is_empty() {
                        let mut drops = bp.data["drops"].as_array().cloned().unwrap_or_default();
                        for d in moved {
                            if !drops.contains(&d) {
                                drops.push(d);
                            }
                        }
                        bp.data["drops"] = drops.into();
                        if original.category == "Components"
                            && original.data["tradable"].is_boolean()
                        {
                            if bp.data["tradable"].is_null() {
                                bp.data["tradable"] = original.data["tradable"].clone();
                            }
                            result.data["tradable"] = false.into();
                            // Trade/ducat metadata from WFCD referred to the blueprint. Keep the official result's other raw fields and never advertise an invented resale value.
                            if let Some(data) = result.data.as_object_mut() {
                                data.remove("ducats");
                                data.remove("primeSellingPrice");
                            }
                            result.data["_blueprintTradeOnly"] = true.into();
                        }
                    }
                }
            }
            // Blueprint is an ingredient, not the output's recipe. No fake
            // blueprint-only crafting action; the exact result owns that recipe.
            // Preserve an existing component's localized name if already known.
            if bp.name == "Blueprint" && bp.name_ru.is_empty() {
                bp.name_ru = "Чертёж".into();
            }
            if bp.data["name"].is_null() {
                bp.data["name"] = bp.name.clone().into();
            }
            if sagek.is_some() && id == SAGEK_HISTORIC {
                // Keep the original ID and exact export for saved references.
                // A distinct visible label explains what the old record is.
                bp.data["_catalogAliasOf"] = SAGEK_CANONICAL.into();
                bp.name = "Sagek Prime Stock Blueprint (historical alias)".into();
                bp.name_ru = if qualified_ru.is_empty() {
                    String::new()
                } else {
                    format!("{qualified_ru} (исторический ID чертежа приклада)")
                };
                bp.data["name"] = bp.name.clone().into();
                bp.data
                    .as_object_mut()
                    .expect("catalogue object")
                    .remove("_officialRecipeLabelEn");
                bp.data
                    .as_object_mut()
                    .expect("catalogue object")
                    .remove("_officialRecipeLabelRu");
                if let Some(canonical) = items.get_mut(SAGEK_CANONICAL) {
                    let mut drops = canonical.data["drops"]
                        .as_array()
                        .cloned()
                        .unwrap_or_default();
                    for d in bp.data["drops"].as_array().into_iter().flatten() {
                        if !drops.contains(d) {
                            drops.push(d.clone());
                        }
                    }
                    canonical.data["drops"] = drops.into();
                    bp.data["drops"] = json!([]);
                    changed.insert(SAGEK_CANONICAL.into());
                }
            } else {
                // Only canonical recipe appears among active crafting choices.
                recipe_ids.push(Value::String(id.into()));
            }
            items.insert(id.into(), bp);
            changed.insert(id.into());
        }
        result.data["_officialRecipeIds"] = recipe_ids.into();
        if let Some(r) = selected
            && result.data["_officialRecipeIds"]
                .as_array()
                .is_some_and(|ids| ids.contains(&r["uniqueName"]))
        {
            let mut components =
                vec![json!({"uniqueName":r["uniqueName"],"itemCount":1,"_recipeBlueprint":true})];
            for i in r["ingredients"].as_array().expect("validated ingredients") {
                components.push(json!({"uniqueName":i["ItemType"],"itemCount":i["ItemCount"]}));
            }
            result.data["components"] = components.into();
            result.data["buildTime"] = r["buildTime"].clone();
            result.data["buildPrice"] = r["buildPrice"].clone();
            result.data["buildQuantity"] = r["num"].clone();
            result.data["consumeOnBuild"] = r["consumeOnUse"].clone();
            result.data["_recipeBlueprintId"] = r["uniqueName"].clone();
            result.data["_officialRecipe"] = (*r).clone();
        }
        items.insert(output.into(), result);
        changed.insert(output.into());
    }
    changed
}

const EQUINOX_ID: &str = "/Lotus/Powersuits/YinYang/YinYang";
const EQUINOX_RESOURCES_EN: &str = "https://content.warframe.com/PublicExport/Manifest/ExportResources_en.json!00_caOBK2DVQxDnYmv-fT2d8Q";
const EQUINOX_RESOURCES_RU: &str = "https://content.warframe.com/PublicExport/Manifest/ExportResources_ru.json!00_TyJuDyfss6XspzMZJkopZA";

#[derive(serde::Deserialize)]
struct EquinoxPart {
    id: String,
    aspect_id: String,
    blueprint_id: String,
    name: String,
    name_ru: String,
    description: String,
    description_ru: String,
    image_name: String,
    drop: Value,
}

/// The two aspects are in WFCD, but their six exact resource identities are
/// absent. Seed only these public DE records before normal recipe merging.
/// The paired blueprint is an independent item; the crafted component never
/// inherits the blueprint's chance or an invented Market listing.
fn seed_equinox(
    items: &mut BTreeMap<String, CatalogItem>,
    manifest: &Value,
) -> anyhow::Result<BTreeSet<String>> {
    let mut added = BTreeSet::new();
    if !items.contains_key(EQUINOX_ID) {
        return Ok(added);
    }
    let parts: Vec<EquinoxPart> =
        serde_json::from_str(include_str!("official_equinox_components.json"))?;
    anyhow::ensure!(parts.len() == 6, "Unexpected Equinox supplement size");
    let rows = manifest["ExportRecipes"]
        .as_array()
        .expect("validated manifest");
    for part in parts {
        if !items.contains_key(&part.aspect_id) {
            continue;
        }
        anyhow::ensure!(
            rows.iter().any(|r| r["resultType"] == part.aspect_id
                && r["ingredients"]
                    .as_array()
                    .is_some_and(|ingredients| ingredients
                        .iter()
                        .any(|i| i["ItemType"] == part.id)))
                && rows
                    .iter()
                    .filter(|r| r["resultType"] == part.id
                        && r["uniqueName"] == part.blueprint_id
                        && r["codexSecret"] != true)
                    .count()
                    == 1,
            "Unverified Equinox ingredient {}",
            part.id
        );
        if !items.contains_key(&part.id) {
            let item = CatalogItem {
                id: part.id.clone(),
                name: part.name.clone(),
                name_ru: part.name_ru.clone(),
                category: "Components".into(),
                description: part.description.clone(),
                description_ru: part.description_ru.clone(),
                data: json!({"uniqueName":part.id,"name":part.name,"description":part.description,"category":"Components","imageName":part.image_name,"codexSecret":false,"masterable":false,"tradable":false,"parentUniqueNames":[EQUINOX_ID],"_equinoxAspectId":part.aspect_id,"_officialResourceSourceEn":EQUINOX_RESOURCES_EN,"_officialResourceSourceRu":EQUINOX_RESOURCES_RU,"_ru":{"name":part.name_ru,"description":part.description_ru}}),
            };
            added.insert(item.id.clone());
            items.insert(item.id.clone(), item);
        }
        if !items.contains_key(&part.blueprint_id) {
            let name = format!("{} Blueprint", part.name);
            let name_ru = format!("{} (чертёж)", part.name_ru);
            let item = CatalogItem {
                id: part.blueprint_id.clone(),
                name: name.clone(),
                name_ru: name_ru.clone(),
                category: "Components".into(),
                description: String::new(),
                description_ru: String::new(),
                data: json!({"uniqueName":part.blueprint_id,"name":name,"category":"Components","imageName":"blueprint.png","masterable":false,"tradable":false,"parentUniqueNames":[EQUINOX_ID],"drops":[part.drop],"_officialDropTableSource":"https://www.warframe.com/droptables","_officialDropTableDate":"2026-12-26","_ru":{"name":name_ru}}),
            };
            added.insert(item.id.clone());
            items.insert(item.id.clone(), item);
        }
    }
    Ok(added)
}

pub(crate) fn apply(items: &mut BTreeMap<String, CatalogItem>) -> anyhow::Result<BTreeSet<String>> {
    let manifest: Value = serde_json::from_str(PINNED)?;
    anyhow::ensure!(
        manifest["ExportRecipes"].as_array().map(Vec::len) == Some(1913),
        "Unexpected pinned DE recipe manifest"
    );
    let mut changed = seed_equinox(items, &manifest)?;
    changed.extend(merge(items, &manifest));
    // Independent resource manifest records a selling-price field. Retain its
    // exact published metadata without promising actual kiosk redemption.
    let resource_prices: Value =
        serde_json::from_str(include_str!("official_resource_prices.json"))?;
    for id in &changed {
        if let Some(item) = items.get_mut(id)
            && item.data["_blueprintTradeOnly"] == true
            && let Some(n) = resource_prices[id].as_u64()
        {
            item.data["_officialResourcePrimeSellingPrice"] = n.into();
            item.data["_officialResourcePriceSource"]="https://content.warframe.com/PublicExport/Manifest/ExportResources_en.json!00_caOBK2DVQxDnYmv-fT2d8Q".into();
        }
    }
    Ok(changed)
}

pub(crate) async fn apply_cached(db: &nexus_database::Database) -> anyhow::Result<()> {
    use nexus_domain::live::Snapshot;
    let key = "catalog:official-recipes-v1";
    let enrichment_version = format!("{VERSION}:labels-v4-sagek");
    if db
        .cached::<String>(key)
        .await?
        .is_some_and(|s| s.data == enrichment_version)
    {
        return Ok(());
    }
    let mut items = db
        .active_catalog_for_enrichment()
        .await?
        .into_iter()
        .map(|i| (i.id.clone(), i))
        .collect();
    let changed = apply(&mut items)?;
    if changed.is_empty() {
        return Ok(());
    }
    let changed: Vec<_> = changed
        .iter()
        .filter_map(|id| items.get(id).cloned())
        .collect();
    db.enrich_catalog_items(&changed).await?;
    db.cache(
        key,
        &Snapshot {
            fetched_at: crate::live::now(),
            data: enrichment_version,
        },
    )
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn item(id: &str, name: &str, data: Value) -> CatalogItem {
        CatalogItem {
            id: id.into(),
            name: name.into(),
            name_ru: String::new(),
            category: "Components".into(),
            description: String::new(),
            description_ru: String::new(),
            data,
        }
    }
    #[test]
    fn verified_sagek_alias_uses_only_obtainable_barrel_blueprint() {
        let manifest: Value = serde_json::from_str(PINNED).unwrap();
        let mut barrel = item(
            SAGEK_RESULT,
            "Barrel",
            json!({"tradable":true,"parentUniqueNames":["/Lotus/Sagek"],"drops":[{"type":SAGEK_REWARD,"location":"Test"}]}),
        );
        barrel.name_ru = "Ствол".into();
        let mut parent = item("/Lotus/Sagek", "Sagek Prime", json!({}));
        parent.name_ru = "Сейджек Прайм".into();
        let mut items = BTreeMap::from([(barrel.id.clone(), barrel), (parent.id.clone(), parent)]);
        merge(&mut items, &manifest);
        assert_eq!(
            items[SAGEK_RESULT].data["_recipeBlueprintId"],
            SAGEK_CANONICAL
        );
        assert_eq!(
            items[SAGEK_RESULT].data["_officialRecipeIds"],
            json!([SAGEK_CANONICAL])
        );
        assert_eq!(
            items[SAGEK_RESULT].data["components"]
                .as_array()
                .unwrap()
                .len(),
            4
        );
        assert_eq!(
            items[SAGEK_CANONICAL].data["drops"][0]["type"],
            SAGEK_REWARD
        );
        assert_eq!(
            items[SAGEK_HISTORIC].data["_catalogAliasOf"],
            SAGEK_CANONICAL
        );
        assert_eq!(
            items[SAGEK_HISTORIC].data["_officialRecipe"]["uniqueName"],
            SAGEK_HISTORIC
        );
        assert!(
            items[SAGEK_HISTORIC].data["drops"]
                .as_array()
                .unwrap()
                .is_empty()
        );
        merge(&mut items, &manifest);
        assert_eq!(
            items[SAGEK_RESULT].data["_recipeBlueprintId"],
            SAGEK_CANONICAL
        );
        assert_eq!(
            items[SAGEK_CANONICAL].data["drops"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        // A conflicting exact historical drop means no fresh alias decision.
        let mut invalid = items.clone();
        invalid.get_mut(SAGEK_HISTORIC).unwrap().data["drops"] =
            json!([{"type":"Sagek Prime Stock Blueprint"}]);
        let variants: Vec<_> = manifest["ExportRecipes"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["resultType"] == SAGEK_RESULT)
            .collect();
        assert!(sagek_alias(SAGEK_RESULT, &variants, &invalid).is_none());
    }

    #[test]
    fn splits_exact_blueprint_from_output_and_keeps_direct_drop() {
        let id = "/Lotus/Part";
        let bp = "/Lotus/PartRecipe";
        let mut items = BTreeMap::from([(
            id.into(),
            item(
                id,
                "Prime Part",
                json!({"tradable":true,"drops":[{"type":"Prime Part Blueprint","location":"Relic"},{"type":"Prime Part","location":"Direct"}]}),
            ),
        )]);
        let manifest = json!({"ExportRecipes":[{"uniqueName":bp,"resultType":id,"num":1,"buildTime":30,"buildPrice":100,"consumeOnUse":false,"primeSellingPrice":15,"ingredients":[{"ItemType":"/Lotus/Ore","ItemCount":2}]}]});
        merge(&mut items, &manifest);
        assert_eq!(items[id].data["components"][0]["uniqueName"], bp);
        assert_eq!(items[id].data["components"][1]["itemCount"], 2);
        assert_eq!(items[id].data["drops"][0]["location"], "Direct");
        assert_eq!(items[bp].data["drops"][0]["location"], "Relic");
        assert_eq!(items[bp].data["_recipeResultId"], id);
        assert_eq!(items[bp].data["ducats"], 15);
        assert_eq!(items[bp].data["tradable"], true);
        assert_eq!(items[id].data["tradable"], false);
        assert!(items[bp].data["components"].is_null());
    }
    /// Audit the pre-repair synthetic database; no personal profile or network required.
    #[tokio::test]
    #[ignore = "requires a copy of the pre-repair catalogue"]
    async fn current_official_recipe_catalogue_audit() -> anyhow::Result<()> {
        let path = std::env::var("NEXUS_RECIPES_AUDIT_DB")?;
        let db = nexus_database::Database::open(std::path::Path::new(&path)).await?;
        let mut items: BTreeMap<_, _> = db
            .active_catalog_for_enrichment()
            .await?
            .into_iter()
            .map(|item| (item.id.clone(), item))
            .collect();
        let original_ids: BTreeSet<_> = items.keys().cloned().collect();
        let manifest: Value = serde_json::from_str(PINNED)?;
        let mut groups = BTreeMap::<String, Vec<&Value>>::new();
        for row in manifest["ExportRecipes"].as_array().unwrap() {
            if let (Some(id), Some(output)) =
                (row["uniqueName"].as_str(), row["resultType"].as_str())
                && !id.is_empty()
                && items.contains_key(output)
                && row["ingredients"].as_array().is_some_and(|r| !r.is_empty())
                && row["codexSecret"] != true
                && !row["secretIngredients"]
                    .as_array()
                    .is_some_and(|r| !r.is_empty())
            {
                groups.entry(output.to_owned()).or_default().push(row);
            }
        }
        let missing: Vec<_> = groups
            .iter()
            .filter(|(id, rows)| {
                rows.len() == 1
                    && !items[*id].data["components"]
                        .as_array()
                        .is_some_and(|r| !r.is_empty())
            })
            .map(|(id, rows)| {
                (
                    id.clone(),
                    rows[0],
                    items[id].data["tradable"].as_bool() == Some(true),
                )
            })
            .collect();
        assert_eq!(
            missing.len(),
            480,
            "fixture must be the pre-repair catalogue"
        );
        let changed = apply(&mut items)?;
        assert!(original_ids.iter().all(|id| items.contains_key(id)));
        let mut trade_corrections = 0;
        let mut unresolved_ingredients = BTreeSet::new();
        for (result, row, was_tradable) in &missing {
            let recipe_id = row["uniqueName"].as_str().unwrap();
            let item = &items[result];
            assert_eq!(item.data["_recipeBlueprintId"], recipe_id, "{result}");
            assert_eq!(item.data["buildTime"], row["buildTime"], "{result}");
            assert_eq!(item.data["buildPrice"], row["buildPrice"], "{result}");
            assert_eq!(
                item.data["components"][0]["uniqueName"], recipe_id,
                "{result}"
            );
            let expected: Vec<_> = row["ingredients"]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| {
                    (
                        r["ItemType"].as_str().unwrap(),
                        r["ItemCount"].as_u64().unwrap(),
                    )
                })
                .collect();
            let actual: Vec<_> = item.data["components"]
                .as_array()
                .unwrap()
                .iter()
                .skip(1)
                .map(|r| {
                    (
                        r["uniqueName"].as_str().unwrap(),
                        r["itemCount"].as_u64().unwrap(),
                    )
                })
                .collect();
            assert_eq!(actual, expected, "{result}");
            for (id, _) in actual {
                if !items.contains_key(id) {
                    unresolved_ingredients.insert(id.to_owned());
                }
            }
            assert_eq!(items[recipe_id].data["_recipeResultId"], result.as_str());
            if *was_tradable {
                assert_eq!(item.data["tradable"], false, "{result}");
                assert_eq!(items[recipe_id].data["tradable"], true, "{recipe_id}");
                trade_corrections += 1;
            }
        }
        assert_eq!(trade_corrections, 162);
        assert!(
            unresolved_ingredients.is_empty(),
            "{unresolved_ingredients:?}"
        );
        let parts: Vec<EquinoxPart> =
            serde_json::from_str(include_str!("official_equinox_components.json"))?;
        for part in parts {
            let result = &items[&part.id];
            let blueprint = &items[&part.blueprint_id];
            assert_eq!(result.name, part.name);
            assert_eq!(result.name_ru, part.name_ru);
            assert_eq!(result.data["_recipeBlueprintId"], part.blueprint_id);
            assert_eq!(result.data["buildTime"], 43200);
            assert_eq!(result.data["buildPrice"], 15000);
            assert_eq!(result.data["tradable"], false);
            assert_eq!(blueprint.data["tradable"], false);
            assert_eq!(blueprint.data["drops"][0], part.drop);
            assert!(result.data["drops"].is_null());
            assert_eq!(blueprint.data["_recipeResultId"], part.id);
            for ingredient in result.data["components"].as_array().unwrap() {
                assert!(items.contains_key(ingredient["uniqueName"].as_str().unwrap()));
            }
        }
        // The audit input is a disposable copy. Verify that the exact IDs
        // also resolve end-to-end through the same planner/Cephalon DB API.
        let profile_before = db.profile().await?;
        let enriched: Vec<_> = changed.iter().map(|id| items[id].clone()).collect();
        db.enrich_catalog_items(&enriched).await?;
        // The live catalogue has four exact Barrel reward observations. Ensure
        // the repaired result is discoverable, the historical identity remains
        // directly accessible, and all required materials actually resolve.
        let barrel = db.item(SAGEK_RESULT).await?;
        assert_eq!(barrel.data["_recipeBlueprintId"], SAGEK_CANONICAL);
        assert_eq!(barrel.data["_officialRecipeIds"], json!([SAGEK_CANONICAL]));
        let canonical = db.item(SAGEK_CANONICAL).await?;
        let drops = canonical.data["drops"].as_array().unwrap();
        assert_eq!(drops.len(), 4);
        assert!(
            drops
                .iter()
                .all(|d| d["type"] == SAGEK_REWARD && d["chance"] == 5.71)
        );
        let historic = db.item(SAGEK_HISTORIC).await?;
        assert_eq!(historic.data["_catalogAliasOf"], SAGEK_CANONICAL);
        for ingredient in barrel.data["components"].as_array().unwrap() {
            assert!(items.contains_key(ingredient["uniqueName"].as_str().unwrap()));
        }
        let results = db.search("Сагек Прайм", "", 0).await?;
        assert_eq!(results[0].name, "Sagek Prime");
        assert_eq!(
            results.iter().filter(|i| i.id == SAGEK_CANONICAL).count(),
            1
        );
        assert!(!results.iter().any(|i| i.id == SAGEK_HISTORIC));
        println!(
            "Sagek: exact weapon first, one public barrel blueprint, 4 source rows, 0 missing materials"
        );

        let (view, goal_id, hypothetical) = db.target_view(EQUINOX_ID).await?;
        assert!(hypothetical);
        let goal = view
            .plan
            .goals
            .iter()
            .find(|g| g.goal.id == goal_id)
            .unwrap();
        assert!(goal.issues.is_empty(), "{:?}", goal.issues);
        let parts: Vec<EquinoxPart> =
            serde_json::from_str(include_str!("official_equinox_components.json"))?;
        for part in parts {
            assert!(goal.needs.iter().any(|need| need.id == part.id));
            assert!(goal.needs.iter().any(|need| need.id == part.blueprint_id));
            assert!(
                db.search(&part.name_ru, "Components", 0)
                    .await?
                    .iter()
                    .any(|item| item.id == part.id)
            );
        }
        assert_eq!(
            serde_json::to_value(db.profile().await?)?,
            serde_json::to_value(profile_before)?
        );
        println!(
            "Equinox: complete hypothetical path, six crafted parts and blueprints, no profile changes"
        );
        println!(
            "{} missing recipes repaired; {} exact tradability corrections; {} source ingredients absent from catalogue; {} changed catalogue identities",
            missing.len(),
            trade_corrections,
            unresolved_ingredients.len(),
            changed.len()
        );
        Ok(())
    }
    #[test]
    fn alternative_recipes_are_not_flattened() {
        let id = "/Lotus/Part";
        let mut items = BTreeMap::from([(id.into(), item(id, "Part", json!({})))]);
        let r = |bp: &str| json!({"uniqueName":bp,"resultType":id,"num":1,"buildTime":30,"buildPrice":100,"ingredients":[{"ItemType":"/Lotus/Ore","ItemCount":2}]});
        merge(
            &mut items,
            &json!({"ExportRecipes":[r("/Lotus/A"),r("/Lotus/B")]}),
        );
        assert!(items[id].data["components"].is_null());
        assert_eq!(
            items[id].data["_officialRecipeIds"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
    }
}
