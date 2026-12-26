//! Prime equipment availability: vendor observations are independent from the
//! catalogue's vault flag and from mission relic availability.
use crate::{
    catalog::CatalogItem,
    live::{Snapshot, timestamp},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeSet;

pub const ROTATION_URL: &str = "https://www.warframe.com/en/shop/prime/resurgence";
pub const LEGENDS_URL: &str = "https://www.warframe.com/en/patch-notes/pc/45-0-0";
pub const RAILJACK_URL: &str =
    "https://forums.warframe.com/topic/1253565-update-29100-corpus-proxima-the-new-railjack/";
pub const DROP_TABLES_URL: &str = "https://www.warframe.com/droptables";
pub const ROTATION_TTL: i64 = 15 * 60;
pub const CATALOG_TTL: i64 = 24 * 60 * 60;

/// First Prime Legends roster, explicitly enumerated by DE Update 45.0.0.
/// Exact game identities from the active WFCD catalogue, not display names.
const LEGENDS: &[&str] = &[
    "/Lotus/Powersuits/Ninja/AshPrime",
    "/Lotus/Powersuits/Ember/EmberPrime",
    "/Lotus/Powersuits/Frost/FrostPrime",
    "/Lotus/Powersuits/Loki/LokiPrime",
    "/Lotus/Powersuits/Mag/MagPrime",
    "/Lotus/Powersuits/Cowgirl/MesaPrime",
    "/Lotus/Powersuits/AntiMatter/NovaPrime",
    "/Lotus/Powersuits/Jade/NyxPrime",
    "/Lotus/Powersuits/Rhino/RhinoPrime",
    "/Lotus/Powersuits/Volt/VoltPrime",
    "/Lotus/Weapons/Tenno/LongGuns/PrimeVectis/PrimeVectisRifle",
    "/Lotus/Types/Sentinels/SentinelPowersuits/PrimeCarrierPowerSuit",
    "/Lotus/Weapons/Tenno/Pistols/PrimeSicarus/PrimeSicarusPistol",
    "/Lotus/Weapons/Tenno/Melee/Glaives/PrimeGlaive/PrimeGlaiveWeapon",
    "/Lotus/Weapons/Tenno/Rifle/LatronPrime",
    "/Lotus/Weapons/Tenno/Melee/Scythe/ReaperWeapon",
    "/Lotus/Weapons/Tenno/Melee/Staff/PrimeBo/PrimeBoWeapon",
    "/Lotus/Types/Sentinels/SentinelPowersuits/PrimeWyrmPowerSuit",
    "/Lotus/Weapons/Tenno/Shotgun/PrimeBoar",
    "/Lotus/Weapons/Tenno/Melee/CronusSword/PrimeCronusLongSword",
    "/Lotus/Weapons/Tenno/Pistols/PrimeAkjagara/AkJagaraPrime",
    "/Lotus/Weapons/Tenno/Melee/Gunblade/RedeemerPrime/RedeemerPrimeWep",
    "/Lotus/Weapons/Tenno/LongGuns/PrimeSoma/PrimeSomaRifle",
    "/Lotus/Weapons/Tenno/Pistols/PrimeVasto/PrimeVastoPistol",
    "/Lotus/Weapons/Tenno/ThrowingWeapons/PrimeThrowingStar/PrimeHikou",
    "/Lotus/Weapons/Tenno/Melee/Axe/PrimeScindo/PrimeScindoWeapon",
    "/Lotus/Weapons/Tenno/LongGuns/PrimeBoltor/PrimeBoltor",
    "/Lotus/Weapons/Tenno/Melee/Gauntlet/PrimeAnkyros/PrimeAnkyros",
    "/Lotus/Powersuits/Archwing/PrimeJetPack/PrimeJetPack",
];
/// DE 29.10 explicitly made Valkyr, Cernos and Venka permanent Railjack
/// relics. Nyx, Hikou and Scindo are now also in the newer Legends roster.
const RAILJACK: &[&str] = &[
    "/Lotus/Powersuits/Berserker/ValkyrPrime",
    "/Lotus/Weapons/Tenno/Bows/PrimeCernos/PrimeCernos",
    "/Lotus/Weapons/Tenno/Melee/PrimeVenKa/PrimeVenkaClaws",
];
const FOUNDERS: &[&str] = &[
    "/Lotus/Powersuits/Excalibur/ExcaliburPrime",
    "/Lotus/Weapons/Tenno/Melee/LongSword/SkanaPrime",
    "/Lotus/Weapons/Tenno/Pistol/LatoPrime",
];
pub fn is_legends(id: &str) -> bool {
    LEGENDS.contains(&id)
}
pub fn is_railjack(id: &str) -> bool {
    RAILJACK.contains(&id)
}
pub fn is_founder(id: &str) -> bool {
    FOUNDERS.contains(&id)
}
pub fn is_prime_equipment(item: &CatalogItem) -> bool {
    item.data["isPrime"] == true && item.data["masterable"] == true
}

/// Both Worldstate formats reuse the regular/prime price names. In the
/// Varzia Manifest, these fields are Aya/Regal Aya, not credits/ducats.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Currency {
    Aya,
    RegalAya,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Offer {
    pub id: String,
    pub name: String,
    pub cost: u64,
    pub currency: Currency,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum RotationSource {
    #[default]
    WarframeStat,
    DigitalExtremes,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Rotation {
    pub activation: i64,
    pub expiry: i64,
    pub fetched_at: i64,
    /// Actual server observation, not the age of the locally fetched response.
    #[serde(default)]
    pub source_at: Option<i64>,
    #[serde(default)]
    pub source: RotationSource,
    pub offers: Vec<Offer>,
    /// Official evergreen inventory is not part of this monthly rotation.
    #[serde(default)]
    pub evergreen: Vec<Offer>,
}
fn offer_rows(rows: &Value, raw_de: bool) -> Option<Vec<Offer>> {
    let rows = rows.as_array()?;
    if rows.len() > 1024 {
        return None;
    }
    let mut offers = Vec::new();
    let mut seen = BTreeSet::new();
    for row in rows {
        let Some(path) = row[if raw_de { "ItemType" } else { "uniqueName" }]
            .as_str()
            .and_then(|v| v.strip_prefix("/Lotus/StoreItems/"))
        else {
            continue;
        };
        if path.is_empty() || path.len() > 512 || path.contains("..") {
            continue;
        }
        let id = format!("/Lotus/{path}");
        let (currency, cost) = match (
            row[if raw_de { "RegularPrice" } else { "credits" }].as_u64(),
            row[if raw_de { "PrimePrice" } else { "ducats" }].as_u64(),
        ) {
            (Some(n), None) if n > 0 && path.starts_with("Types/Game/Projections/") => {
                (Currency::Aya, n)
            }
            (None, Some(n)) if n > 0 && !path.starts_with("Types/Game/Projections/") => {
                (Currency::RegalAya, n)
            }
            _ => continue,
        };
        if !seen.insert(id.clone()) {
            continue;
        }
        let name = if raw_de {
            path.rsplit('/').next().unwrap_or(path).to_owned()
        } else {
            row["item"]
                .as_str()
                .filter(|v| !v.trim().is_empty() && v.len() <= 256)
                .unwrap_or(path)
                .to_owned()
        };
        offers.push(Offer {
            id,
            name,
            cost,
            currency,
        });
    }
    Some(offers)
}
fn official_date(v: &Value) -> Option<i64> {
    let ms = v["$date"]["$numberLong"].as_str()?.parse::<i64>().ok()?;
    if ms <= 0 {
        return None;
    }
    Some(ms / 1000)
}
fn timely(server: i64, fetched: i64) -> bool {
    (fetched.saturating_sub(180)..=fetched.saturating_add(60)).contains(&server)
}
impl Rotation {
    pub fn from_snapshot(s: &Snapshot<Value>) -> Option<Self> {
        Self::from_wfcd(&s.data, s.fetched_at)
    }
    pub fn from_wfcd(data: &Value, fetched_at: i64) -> Option<Self> {
        let t = &data["vaultTrader"];
        let activation = timestamp(t["activation"].as_str()?)?;
        let expiry = timestamp(t["expiry"].as_str()?)?;
        if activation >= expiry {
            return None;
        }
        let offers = offer_rows(&t["inventory"], false)?;
        (!offers.is_empty()).then_some(Self {
            activation,
            expiry,
            fetched_at,
            source_at: data["timestamp"].as_str().and_then(timestamp),
            source: RotationSource::WarframeStat,
            offers,
            evergreen: Vec::new(),
        })
    }
    /// Direct official DE fallback from the same raw Worldstate used by the
    /// cycle service. Do not mix PrimeLegendsManifest/EvergreenManifest with
    /// the dated monthly Manifest; do not identify items by package labels.
    pub fn from_de_worldstate(raw: &Value, fetched_at: i64) -> Option<Self> {
        let source_at = raw["Time"].as_i64()?;
        if !timely(source_at, fetched_at) {
            return None;
        }
        let mut matches = raw["PrimeVaultTraders"].as_array()?.iter().filter_map(|t| {
            if t["Node"].as_str() != Some("TradeHUB1") {
                return None;
            }
            let start = official_date(&t["Activation"])?;
            let end = official_date(&t["Expiry"])?;
            (start < end && start <= source_at && source_at < end).then_some((t, start, end))
        });
        let (t, activation, expiry) = matches.next()?;
        if matches.next().is_some() {
            return None;
        }
        let offers = offer_rows(&t["Manifest"], true)?;
        if offers.is_empty() {
            return None;
        }
        let evergreen = offer_rows(&t["EvergreenManifest"], true).unwrap_or_default();
        Some(Self {
            activation,
            expiry,
            fetched_at,
            source_at: Some(source_at),
            source: RotationSource::DigitalExtremes,
            offers,
            evergreen,
        })
    }
    pub fn current(&self, now: i64) -> bool {
        self.source_at
            .is_some_and(|s| timely(s, self.fetched_at) && self.activation <= s && s < self.expiry)
            && self.activation <= now
            && now < self.expiry
            && self.fetched_at <= now.saturating_add(60)
            && now.saturating_sub(self.fetched_at) < ROTATION_TTL
    }
    pub fn offer(&self, id: &str) -> Option<&Offer> {
        self.offers.iter().find(|r| r.id == id)
    }
    pub fn evergreen_offer(&self, id: &str) -> Option<&Offer> {
        self.evergreen.iter().find(|r| r.id == id)
    }
    /// Prefer a current official observation (it also contains Evergreen),
    /// then the newest available dated snapshot. A stale record isn't fresh.
    pub fn choose(primary: Option<Self>, official: Option<Self>, now: i64) -> Option<Self> {
        match (primary, official) {
            (Some(a), Some(b)) => Some(
                if b.current(now) || (!a.current(now) && b.fetched_at >= a.fetched_at) {
                    b
                } else {
                    a
                },
            ),
            (a, b) => a.or(b),
        }
    }
}
/// Count exact recipe components with a published non-event mission relic
/// source at the recorded DE drop-table snapshot. Zero is not evidence that
/// a component is unobtainable (other systems and archived relics remain).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MissionEvidence {
    pub found: usize,
    pub total: usize,
    pub snapshot_at: Option<i64>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Availability {
    Resurgence,
    Legends,
    Railjack,
    Evergreen,
    MissionRelics,
    PartialMissionRelics,
    LastSeen,
    CatalogueActive,
    Vaulted,
    Founders,
    Other,
    Unknown,
}
/// Independent answer to “is this Prime in the Vault?” In particular a
/// temporary Varzia listing is not evidence that normal mission rotation
/// returned. Missing or stale snapshots cannot establish a current yes/no.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VaultStatus {
    Yes,
    No,
    Unknown,
    NotApplicable,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VaultBasis {
    Founders,
    DependentOrSpecial,
    Legends,
    Railjack,
    MissionTable,
    TemporaryRotation,
    Catalogue,
    Unknown,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VaultAssessment {
    pub status: VaultStatus,
    pub basis: VaultBasis,
    pub observed_at: Option<i64>,
}
fn fresh_at(at: Option<i64>, now: i64) -> bool {
    at.is_some_and(|t| t > 0 && t <= now.saturating_add(60) && now.saturating_sub(t) < CATALOG_TTL)
}
pub fn current_catalogue_flag(flag: Option<bool>, at: Option<i64>, now: i64) -> Option<bool> {
    flag.filter(|_| fresh_at(at, now))
}

impl MissionEvidence {
    pub fn fresh(&self, now: i64) -> bool {
        fresh_at(self.snapshot_at, now)
    }
    pub fn complete(&self) -> bool {
        self.total > 0 && self.found == self.total
    }
}
pub fn vault_status(
    id: &str,
    vaulted: Option<bool>,
    recipe: bool,
    catalogue_at: Option<i64>,
    mission: MissionEvidence,
    rotation: Option<&Rotation>,
    now: i64,
) -> VaultAssessment {
    let answer = |status, basis, observed_at| VaultAssessment {
        status,
        basis,
        observed_at,
    };
    if is_founder(id) {
        return answer(VaultStatus::NotApplicable, VaultBasis::Founders, None);
    }
    if is_legends(id) {
        return answer(VaultStatus::No, VaultBasis::Legends, None);
    }
    if is_railjack(id) {
        return answer(VaultStatus::No, VaultBasis::Railjack, None);
    }
    if !recipe {
        return answer(
            VaultStatus::NotApplicable,
            VaultBasis::DependentOrSpecial,
            None,
        );
    }
    if mission.fresh(now) && mission.complete() {
        return answer(
            VaultStatus::No,
            VaultBasis::MissionTable,
            mission.snapshot_at,
        );
    }
    if let Some(r) = rotation.filter(|r| {
        r.current(now)
            && r.offer(id)
                .is_some_and(|o| o.currency == Currency::RegalAya)
    }) {
        return answer(VaultStatus::Yes, VaultBasis::TemporaryRotation, r.source_at);
    }
    if let Some(v) = current_catalogue_flag(vaulted, catalogue_at, now) {
        return answer(
            if v { VaultStatus::Yes } else { VaultStatus::No },
            VaultBasis::Catalogue,
            catalogue_at,
        );
    }
    answer(VaultStatus::Unknown, VaultBasis::Unknown, None)
}
pub fn availability(
    id: &str,
    vaulted: Option<bool>,
    recipe: bool,
    mission: MissionEvidence,
    rotation: Option<&Rotation>,
    now: i64,
) -> Availability {
    if is_founder(id) {
        return Availability::Founders;
    }
    if is_legends(id) {
        return Availability::Legends;
    }
    if is_railjack(id) {
        return Availability::Railjack;
    }
    let found = rotation.and_then(|r| r.offer(id)).is_some();
    if found && rotation.is_some_and(|r| r.current(now)) {
        return Availability::Resurgence;
    }
    if rotation.is_some_and(|r| r.current(now) && r.evergreen_offer(id).is_some()) {
        return Availability::Evergreen;
    }
    if mission.fresh(now) && mission.complete() {
        return Availability::MissionRelics;
    }
    if mission.fresh(now) && mission.found > 0 {
        return Availability::PartialMissionRelics;
    }
    if found {
        return Availability::LastSeen;
    }
    if !recipe {
        return Availability::Other;
    }
    match vaulted {
        Some(false) => Availability::CatalogueActive,
        Some(true) => Availability::Vaulted,
        None => Availability::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn official_manifest_separates_monthly_evergreen_and_legends() {
        let now = timestamp("2026-12-26T06:40:00Z").unwrap();
        let official = |sec: i64| json!({"$date":{"$numberLong":(sec*1000).to_string()}});
        let vendor = json!({"Node":"TradeHUB1","Activation":official(now-86400),"Expiry":official(now+86400),"Manifest":[
            {"ItemType":"/Lotus/StoreItems/Powersuits/Wraith/SevagothPrime","PrimePrice":3},
            {"ItemType":"/Lotus/StoreItems/Types/Game/Projections/T1VoidProjectionSevagothHydroidVaultABronze","RegularPrice":1},
            {"ItemType":"/Lotus/Types/StoreItems/Packages/MegaPrimeVault/Fake","PrimePrice":6}],
            "EvergreenManifest":[{"ItemType":"/Lotus/StoreItems/Weapons/Tenno/Rifle/BratonPrime","PrimePrice":1}],
            "PrimeLegendsManifest":[{"ItemType":"/Lotus/StoreItems/Powersuits/Frost/FrostPrime","PrimePrice":4}]});
        let raw = json!({"Time":now-1,"PrimeVaultTraders":[vendor.clone()]});
        let r = Rotation::from_de_worldstate(&raw, now).unwrap();
        let frame = "/Lotus/Powersuits/Wraith/SevagothPrime";
        let braton = "/Lotus/Weapons/Tenno/Rifle/BratonPrime";
        assert_eq!(r.source, RotationSource::DigitalExtremes);
        assert!(r.current(now));
        assert_eq!(r.offers.len(), 2);
        assert_eq!(r.offer(frame).unwrap().cost, 3);
        assert_eq!(r.offers[1].currency, Currency::Aya);
        assert!(r.offer(braton).is_none());
        assert_eq!(r.evergreen_offer(braton).unwrap().cost, 1);
        assert!(r.offer("/Lotus/Powersuits/Frost/FrostPrime").is_none());
        assert_eq!(
            vault_status(
                frame,
                None,
                true,
                None,
                MissionEvidence::default(),
                Some(&r),
                now
            )
            .basis,
            VaultBasis::TemporaryRotation
        );
        assert_eq!(
            vault_status(
                braton,
                None,
                true,
                None,
                MissionEvidence::default(),
                Some(&r),
                now
            )
            .status,
            VaultStatus::Unknown
        );
        assert!(!r.current(now + ROTATION_TTL));
        assert!(Rotation::from_de_worldstate(&raw, now + 181).is_none());
        assert!(
            Rotation::from_de_worldstate(
                &json!({"Time":now,"PrimeVaultTraders":[vendor.clone(),vendor]}),
                now
            )
            .is_none()
        );
    }
    #[test]
    fn explicit_vault_status_separates_acquisition_and_stale_evidence() {
        let now = 1_798_267_200;
        let mission = MissionEvidence {
            found: 4,
            total: 4,
            snapshot_at: Some(now - 100),
        };
        let none = MissionEvidence::default();
        let a = vault_status(
            "exact",
            Some(true),
            true,
            Some(now - 50),
            mission,
            None,
            now,
        );
        assert_eq!(
            (a.status, a.basis),
            (VaultStatus::No, VaultBasis::MissionTable)
        );
        let partial = MissionEvidence {
            found: 3,
            ..mission
        };
        assert_eq!(
            vault_status(
                "exact",
                Some(true),
                true,
                Some(now - 50),
                partial,
                None,
                now
            )
            .status,
            VaultStatus::Yes
        );
        assert_eq!(
            vault_status("exact", Some(false), true, Some(now - 50), none, None, now).status,
            VaultStatus::No
        );
        assert_eq!(
            vault_status(
                "exact",
                Some(true),
                true,
                Some(now - CATALOG_TTL),
                none,
                None,
                now
            )
            .status,
            VaultStatus::Unknown
        );
        assert_eq!(
            vault_status("exact", None, true, None, mission, None, now + CATALOG_TTL).status,
            VaultStatus::Unknown
        );
        assert_eq!(
            vault_status(
                "/Lotus/Powersuits/Rhino/RhinoPrime",
                Some(true),
                true,
                None,
                none,
                None,
                now
            )
            .basis,
            VaultBasis::Legends
        );
        assert_eq!(
            vault_status(
                "/Lotus/Powersuits/Excalibur/ExcaliburPrime",
                Some(true),
                false,
                None,
                none,
                None,
                now
            )
            .status,
            VaultStatus::NotApplicable
        );
        assert_eq!(
            vault_status(
                "special",
                Some(true),
                false,
                Some(now - 50),
                none,
                None,
                now
            )
            .basis,
            VaultBasis::DependentOrSpecial
        );
    }
    #[test]
    fn permanently_unvaulted_railjack_overrides_old_catalogue_flags() {
        let id = "/Lotus/Powersuits/Berserker/ValkyrPrime";
        let a = vault_status(
            id,
            Some(true),
            true,
            None,
            MissionEvidence::default(),
            None,
            100,
        );
        assert_eq!((a.status, a.basis), (VaultStatus::No, VaultBasis::Railjack));
        assert_eq!(
            availability(id, Some(true), true, MissionEvidence::default(), None, 100),
            Availability::Railjack
        );
    }
    #[test]
    fn vendor_currency_exact_identity_and_stale_observations() {
        let activation = "2026-12-01T00:00:00Z";
        let expiry = "2027-01-01T00:00:00Z";
        let now = timestamp("2026-12-25T00:00:00Z").unwrap();
        let s = Snapshot {
            fetched_at: now - 5,
            data: json!({"timestamp":"2026-12-24T23:59:55Z","vaultTrader":{"activation":activation,"expiry":expiry,"inventory":[
                {"uniqueName":"/Lotus/StoreItems/Powersuits/Wraith/SevagothPrime","item":"Sevagoth Prime","ducats":3,"credits":null},
                {"uniqueName":"/Lotus/StoreItems/Types/Game/Projections/T1VoidProjectionSevagothHydroidVaultABronze","item":"Lith S20","ducats":null,"credits":1},
                {"uniqueName":"/Lotus/Types/StoreItems/Packages/MegaPrimeVault/Fake","item":"Bundle","ducats":3,"credits":null},
                {"uniqueName":"/Lotus/StoreItems/Powersuits/Other","item":"Fake","ducats":3,"credits":2}
            ]}}),
        };
        let r = Rotation::from_snapshot(&s).unwrap();
        let id = "/Lotus/Powersuits/Wraith/SevagothPrime";
        assert_eq!(r.offers.len(), 2);
        assert_eq!(r.offer(id).unwrap().currency, Currency::RegalAya);
        assert_eq!(r.offers[1].currency, Currency::Aya);
        assert_eq!(
            availability(
                id,
                Some(true),
                true,
                MissionEvidence::default(),
                Some(&r),
                now
            ),
            Availability::Resurgence
        );
        assert_eq!(
            availability(
                id,
                Some(true),
                true,
                MissionEvidence::default(),
                Some(&r),
                now + ROTATION_TTL
            ),
            Availability::LastSeen
        );
        assert!(!r.current(timestamp(expiry).unwrap()));
        assert_eq!(
            availability(
                "/Lotus/Powersuits/Rhino/RhinoPrime",
                Some(true),
                true,
                MissionEvidence::default(),
                None,
                now
            ),
            Availability::Legends
        );
        assert_eq!(
            availability(
                "/Lotus/Powersuits/Excalibur/ExcaliburPrime",
                Some(true),
                false,
                MissionEvidence::default(),
                None,
                now
            ),
            Availability::Founders
        );
    }
    #[test]
    fn only_confirmed_mission_component_counts_change_catalogue_labels() {
        let b = MissionEvidence {
            found: 2,
            total: 4,
            snapshot_at: Some(10),
        };
        assert_eq!(
            availability("prime", Some(true), true, b, None, 20),
            Availability::PartialMissionRelics
        );
        let b = MissionEvidence { found: 4, ..b };
        assert_eq!(
            availability("prime", Some(true), true, b, None, 20),
            Availability::MissionRelics
        );
        let b = MissionEvidence {
            snapshot_at: None,
            ..b
        };
        assert_eq!(
            availability("prime", Some(true), true, b, None, 20),
            Availability::Vaulted
        );
    }
}
