//! Rank endpoints for independently verified frame identities. Numerical facts verified
//! against the public Digital Extremes Warframe catalogue
//! https://www.warframe.com/en/game/warframes/<slug> (2026-12-25) or Update 34
//! https://www.warframe.com/en/patch-notes/pc/34-0-0.
//! The base fingerprint must match the installed catalogue exactly. No guessed
//! interpolation of intermediate ranks or assumptions for special equipment.
use crate::catalog::CatalogItem;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameStats {
    pub health: f64,
    pub shield: f64,
    pub armor: f64,
    pub power: f64,
}

type Record = (&'static str, &'static str, [u16; 4], [u16; 4]);
const FRAMES: &[Record] = &[
    (
        "/Lotus/Powersuits/Alchemist/Alchemist",
        "Lavos",
        [540, 270, 575, 0],
        [740, 370, 675, 0],
    ), // lavos
    (
        "/Lotus/Powersuits/Alchemist/LavosPrime",
        "Lavos Prime",
        [600, 310, 575, 0],
        [800, 410, 675, 0],
    ), // lavos
    (
        "/Lotus/Powersuits/AntiMatter/Anti",
        "Nova",
        [270, 180, 105, 175],
        [370, 280, 105, 225],
    ), // nova
    (
        "/Lotus/Powersuits/AntiMatter/NovaPrime",
        "Nova Prime",
        [270, 270, 135, 215],
        [370, 370, 135, 265],
    ), // nova
    (
        "/Lotus/Powersuits/Banshee/Banshee",
        "Banshee",
        [270, 270, 105, 175],
        [370, 370, 105, 225],
    ), // banshee
    (
        "/Lotus/Powersuits/Banshee/BansheePrime",
        "Banshee Prime",
        [270, 270, 135, 215],
        [370, 370, 135, 265],
    ), // banshee
    (
        "/Lotus/Powersuits/Bard/Bard",
        "Octavia",
        [270, 180, 160, 175],
        [370, 280, 160, 225],
    ), // octavia
    (
        "/Lotus/Powersuits/Bard/OctaviaPrime",
        "Octavia Prime",
        [270, 270, 160, 215],
        [370, 370, 160, 265],
    ), // octavia
    (
        "/Lotus/Powersuits/Berserker/Berserker",
        "Valkyr",
        [650, 135, 855, 100],
        [750, 185, 855, 150],
    ), // valkyr
    (
        "/Lotus/Powersuits/Berserker/ValkyrPrime",
        "Valkyr Prime",
        [650, 135, 1000, 175],
        [750, 185, 1000, 225],
    ), // valkyr
    (
        "/Lotus/Powersuits/Brawler/AtlasPrime",
        "Atlas Prime",
        [550, 455, 500, 215],
        [650, 555, 500, 265],
    ), // atlas
    (
        "/Lotus/Powersuits/Brawler/Brawler",
        "Atlas",
        [270, 270, 475, 175],
        [370, 370, 475, 225],
    ), // atlas
    (
        "/Lotus/Powersuits/BrokenFrame/BrokenFrame",
        "Xaku",
        [269, 239, 146, 160],
        [359, 329, 146, 230],
    ), // xaku
    (
        "/Lotus/Powersuits/BrokenFrame/XakuPrime",
        "Xaku Prime",
        [269, 263, 167, 181],
        [359, 353, 167, 251],
    ), // xaku
    (
        "/Lotus/Powersuits/Brysko/Brysko",
        "Brysko",
        [675, 200, 600, 175],
        [775, 300, 600, 225],
    ), // brysko
    (
        "/Lotus/Powersuits/Choir/Choir",
        "Jade",
        [365, 450, 135, 150],
        [465, 550, 135, 200],
    ), // jade
    (
        "/Lotus/Powersuits/ConcreteFrame/ConcreteFrame",
        "Qorvex",
        [600, 200, 875, 150],
        [700, 300, 875, 200],
    ), // qorvex
    (
        "/Lotus/Powersuits/Cowgirl/Cowgirl",
        "Mesa",
        [365, 180, 105, 100],
        [465, 280, 105, 150],
    ), // mesa
    (
        "/Lotus/Powersuits/Cowgirl/MesaPrime",
        "Mesa Prime",
        [400, 180, 135, 140],
        [500, 280, 135, 190],
    ), // mesa
    (
        "/Lotus/Powersuits/Dagath/Dagath",
        "Dagath",
        [566, 150, 125, 175],
        [666, 250, 125, 225],
    ), // dagath
    (
        "/Lotus/Powersuits/DemonFrame/DemonFrame",
        "Uriel",
        [566, 566, 105, 100],
        [666, 666, 105, 150],
    ), // uriel
    (
        "/Lotus/Powersuits/Devourer/Devourer",
        "Grendel",
        [1095, 95, 370, 175],
        [1295, 95, 370, 225],
    ), // grendel
    (
        "/Lotus/Powersuits/Devourer/GrendelPrime",
        "Grendel Prime",
        [1095, 95, 400, 200],
        [1295, 95, 400, 250],
    ), // grendel
    (
        "/Lotus/Powersuits/Dragon/ChromaPrime",
        "Chroma Prime",
        [270, 270, 450, 200],
        [370, 370, 450, 300],
    ), // chroma
    (
        "/Lotus/Powersuits/Dragon/Dragon",
        "Chroma",
        [270, 270, 370, 175],
        [370, 370, 370, 225],
    ), // chroma
    (
        "/Lotus/Powersuits/Duelist/Duelist",
        "Narin",
        [270, 550, 165, 200],
        [370, 650, 165, 250],
    ), // narin
    (
        "/Lotus/Powersuits/Ember/Ember",
        "Ember",
        [270, 270, 135, 175],
        [370, 370, 135, 225],
    ), // ember
    (
        "/Lotus/Powersuits/Ember/EmberPrime",
        "Ember Prime",
        [270, 365, 160, 175],
        [370, 465, 160, 225],
    ), // ember
    (
        "/Lotus/Powersuits/Excalibur/Excalibur",
        "Excalibur",
        [270, 270, 240, 100],
        [370, 370, 240, 150],
    ), // excalibur
    (
        "/Lotus/Powersuits/Excalibur/ExcaliburPrime",
        "Excalibur Prime",
        [270, 270, 315, 175],
        [370, 370, 315, 225],
    ), // Update 34
    (
        "/Lotus/Powersuits/Excalibur/ExcaliburUmbra",
        "Excalibur Umbra",
        [270, 270, 315, 175],
        [370, 370, 315, 225],
    ), // Update 34
    (
        "/Lotus/Powersuits/Fairy/Fairy",
        "Titania",
        [270, 270, 105, 175],
        [370, 370, 105, 225],
    ), // titania
    (
        "/Lotus/Powersuits/Fairy/TitaniaPrime",
        "Titania Prime",
        [365, 270, 135, 215],
        [465, 370, 135, 265],
    ), // titania
    (
        "/Lotus/Powersuits/Frost/Frost",
        "Frost",
        [270, 455, 315, 100],
        [370, 555, 315, 150],
    ), // frost
    (
        "/Lotus/Powersuits/Frost/FrostPrime",
        "Frost Prime",
        [270, 550, 315, 100],
        [370, 650, 315, 150],
    ), // frost
    (
        "/Lotus/Powersuits/Frumentarius/Frumentarius",
        "Cyte-09",
        [225, 135, 150, 180],
        [325, 235, 150, 230],
    ), // cyte-09
    (
        "/Lotus/Powersuits/Garuda/Garuda",
        "Garuda",
        [270, 270, 315, 140],
        [370, 370, 315, 240],
    ), // garuda
    (
        "/Lotus/Powersuits/Garuda/GarudaPrime",
        "Garuda Prime",
        [270, 270, 420, 220],
        [370, 370, 420, 320],
    ), // garuda
    (
        "/Lotus/Powersuits/Geode/CitrinePrime",
        "Citrine Prime",
        [400, 270, 325, 150],
        [500, 370, 325, 200],
    ), // citrine
    (
        "/Lotus/Powersuits/Geode/Geode",
        "Citrine",
        [400, 270, 265, 130],
        [500, 370, 265, 180],
    ), // citrine
    (
        "/Lotus/Powersuits/Glass/GaraPrime",
        "Gara Prime",
        [345, 270, 200, 175],
        [445, 370, 200, 225],
    ), // gara
    (
        "/Lotus/Powersuits/Glass/Glass",
        "Gara",
        [270, 270, 160, 175],
        [370, 370, 160, 225],
    ), // gara
    (
        "/Lotus/Powersuits/Gyre/Gyre",
        "Gyre",
        [270, 550, 105, 190],
        [370, 650, 105, 240],
    ), // gyre
    (
        "/Lotus/Powersuits/Gyre/GyrePrime",
        "Gyre Prime",
        [345, 640, 105, 190],
        [445, 740, 105, 240],
    ), // gyre
    (
        "/Lotus/Powersuits/Harlequin/Harlequin",
        "Mirage",
        [200, 200, 105, 175],
        [300, 300, 105, 225],
    ), // mirage
    (
        "/Lotus/Powersuits/Harlequin/MiragePrime",
        "Mirage Prime",
        [200, 310, 185, 175],
        [300, 410, 185, 225],
    ), // mirage
    (
        "/Lotus/Powersuits/Hoplite/Hoplite",
        "Styanax",
        [270, 825, 265, 175],
        [370, 925, 265, 225],
    ), // styanax
    (
        "/Lotus/Powersuits/Hoplite/StyanaxPrime",
        "Styanax Prime",
        [270, 925, 265, 215],
        [370, 1025, 265, 265],
    ), // styanax
    (
        "/Lotus/Powersuits/Infestation/Infestation",
        "Nidus",
        [675, 0, 350, 100],
        [775, 0, 450, 150],
    ), // nidus-prime
    (
        "/Lotus/Powersuits/Infestation/InfestationPrime",
        "Nidus Prime",
        [825, 0, 425, 140],
        [925, 0, 525, 190],
    ), // nidus-prime
    (
        "/Lotus/Powersuits/Inkblot/Inkblot",
        "Follie",
        [485, 225, 325, 175],
        [585, 325, 325, 225],
    ), // follie
    (
        "/Lotus/Powersuits/IronFrame/IronFrame",
        "Hildryn",
        [180, 1280, 315, 0],
        [280, 1780, 315, 0],
    ), // hildryn
    (
        "/Lotus/Powersuits/IronFrame/IronFramePrime",
        "Hildryn Prime",
        [270, 1380, 315, 0],
        [370, 1880, 315, 0],
    ), // hildryn
    (
        "/Lotus/Powersuits/Jade/Jade",
        "Nyx",
        [270, 270, 105, 175],
        [370, 370, 105, 225],
    ), // nyx
    (
        "/Lotus/Powersuits/Jade/NyxPrime",
        "Nyx Prime",
        [270, 365, 135, 175],
        [370, 465, 135, 225],
    ), // nyx
    (
        "/Lotus/Powersuits/Khora/Khora",
        "Khora",
        [365, 270, 290, 140],
        [465, 370, 290, 190],
    ), // khora
    (
        "/Lotus/Powersuits/Khora/KhoraPrime",
        "Khora Prime",
        [365, 365, 345, 175],
        [465, 465, 345, 225],
    ), // khora
    (
        "/Lotus/Powersuits/Koumei/Koumei",
        "Koumei",
        [344, 122, 444, 122],
        [444, 222, 444, 222],
    ), // koumei
    (
        "/Lotus/Powersuits/Loki/Loki",
        "Loki",
        [180, 180, 105, 175],
        [280, 280, 105, 225],
    ), // loki
    (
        "/Lotus/Powersuits/Loki/LokiPrime",
        "Loki Prime",
        [180, 180, 135, 215],
        [280, 280, 135, 265],
    ), // loki
    (
        "/Lotus/Powersuits/Mag/Mag",
        "Mag",
        [180, 455, 105, 140],
        [280, 555, 105, 190],
    ), // mag
    (
        "/Lotus/Powersuits/Mag/MagPrime",
        "Mag Prime",
        [270, 455, 135, 215],
        [370, 555, 135, 265],
    ), // mag
    (
        "/Lotus/Powersuits/Magician/LimboPrime",
        "Limbo Prime",
        [270, 270, 135, 215],
        [370, 370, 135, 265],
    ), // limbo
    (
        "/Lotus/Powersuits/Magician/Magician",
        "Limbo",
        [270, 180, 105, 175],
        [370, 280, 105, 225],
    ), // limbo
    (
        "/Lotus/Powersuits/MonkeyKing/MonkeyKing",
        "Wukong",
        [455, 270, 265, 130],
        [555, 370, 265, 180],
    ), // wukong
    (
        "/Lotus/Powersuits/MonkeyKing/WukongPrime",
        "Wukong Prime",
        [455, 345, 290, 145],
        [555, 445, 290, 195],
    ), // wukong
    (
        "/Lotus/Powersuits/Necro/Necro",
        "Nekros",
        [270, 235, 105, 100],
        [370, 335, 105, 150],
    ), // nekros
    (
        "/Lotus/Powersuits/Necro/NekrosPrime",
        "Nekros Prime",
        [270, 455, 135, 140],
        [370, 555, 135, 190],
    ), // nekros
    (
        "/Lotus/Powersuits/Nezha/Nezha",
        "Nezha",
        [365, 135, 200, 175],
        [465, 185, 200, 225],
    ), // nezha
    (
        "/Lotus/Powersuits/Nezha/NezhaPrime",
        "Nezha Prime",
        [365, 135, 265, 175],
        [465, 185, 265, 225],
    ), // nezha
    (
        "/Lotus/Powersuits/Ninja/AshPrime",
        "Ash Prime",
        [455, 365, 185, 100],
        [555, 465, 185, 150],
    ), // ash
    (
        "/Lotus/Powersuits/Ninja/Ninja",
        "Ash",
        [455, 270, 105, 100],
        [555, 370, 105, 150],
    ), // ash
    (
        "/Lotus/Powersuits/Nokko/Nokko",
        "Nokko",
        [150, 300, 135, 130],
        [250, 400, 135, 180],
    ), // nokko
    (
        "/Lotus/Powersuits/Odalisk/Odalisk",
        "Protea",
        [270, 455, 135, 175],
        [370, 555, 135, 225],
    ), // protea
    (
        "/Lotus/Powersuits/Odalisk/ProteaPrime",
        "Protea Prime",
        [270, 455, 185, 200],
        [370, 555, 185, 250],
    ), // protea
    (
        "/Lotus/Powersuits/Oraxia/Oraxia",
        "Oraxia",
        [575, 125, 125, 150],
        [675, 225, 125, 200],
    ), // oraxia
    (
        "/Lotus/Powersuits/Pacifist/BaruukPrime",
        "Baruuk Prime",
        [180, 365, 240, 200],
        [280, 465, 240, 300],
    ), // baruuk
    (
        "/Lotus/Powersuits/Pacifist/Pacifist",
        "Baruuk",
        [180, 270, 185, 200],
        [280, 370, 185, 300],
    ), // baruuk
    (
        "/Lotus/Powersuits/Pagemaster/Pagemaster",
        "Dante",
        [300, 150, 145, 200],
        [390, 240, 145, 270],
    ), // dante
    (
        "/Lotus/Powersuits/Paladin/Paladin",
        "Oberon",
        [365, 270, 385, 175],
        [465, 370, 385, 225],
    ), // oberon
    (
        "/Lotus/Powersuits/Paladin/PaladinPrime",
        "Oberon Prime",
        [365, 270, 450, 215],
        [465, 370, 450, 265],
    ), // oberon
    (
        "/Lotus/Powersuits/PaxDuviricus/KullervoPrime",
        "Kullervo Prime",
        [1005, 0, 625, 200],
        [1205, 0, 725, 250],
    ), // kullervo
    (
        "/Lotus/Powersuits/PaxDuviricus/PaxDuviricus",
        "Kullervo",
        [1005, 0, 550, 175],
        [1205, 0, 650, 225],
    ), // kullervo
    (
        "/Lotus/Powersuits/Pirate/HydroidPrime",
        "Hydroid Prime",
        [550, 270, 290, 175],
        [650, 370, 290, 225],
    ), // hydroid
    (
        "/Lotus/Powersuits/Pirate/Pirate",
        "Hydroid",
        [365, 270, 240, 140],
        [465, 370, 240, 190],
    ), // hydroid
    (
        "/Lotus/Powersuits/Priest/HarrowPrime",
        "Harrow Prime",
        [270, 640, 185, 140],
        [370, 740, 185, 190],
    ), // harrow
    (
        "/Lotus/Powersuits/Priest/Priest",
        "Harrow",
        [270, 455, 185, 100],
        [370, 555, 185, 150],
    ), // harrow
    (
        "/Lotus/Powersuits/Ranger/IvaraPrime",
        "Ivara Prime",
        [180, 455, 135, 250],
        [280, 555, 135, 300],
    ), // ivara
    (
        "/Lotus/Powersuits/Ranger/Ranger",
        "Ivara",
        [180, 270, 105, 215],
        [280, 370, 105, 265],
    ), // ivara
    (
        "/Lotus/Powersuits/Revenant/Revenant",
        "Revenant",
        [270, 635, 135, 140],
        [370, 735, 135, 190],
    ), // revenant
    (
        "/Lotus/Powersuits/Revenant/RevenantPrime",
        "Revenant Prime",
        [270, 825, 135, 175],
        [370, 925, 135, 225],
    ), // revenant
    (
        "/Lotus/Powersuits/Rhino/Rhino",
        "Rhino",
        [270, 455, 240, 100],
        [370, 555, 240, 150],
    ), // rhino
    (
        "/Lotus/Powersuits/Rhino/RhinoPrime",
        "Rhino Prime",
        [270, 455, 290, 100],
        [370, 555, 290, 150],
    ), // rhino
    (
        "/Lotus/Powersuits/Runner/GaussPrime",
        "Gauss Prime",
        [270, 550, 185, 175],
        [370, 650, 185, 225],
    ), // gauss
    (
        "/Lotus/Powersuits/Runner/Runner",
        "Gauss",
        [270, 455, 185, 175],
        [370, 555, 185, 225],
    ), // gauss
    (
        "/Lotus/Powersuits/Sandman/InarosPrime",
        "Inaros Prime",
        [2215, 0, 240, 140],
        [2415, 0, 240, 190],
    ), // inaros
    (
        "/Lotus/Powersuits/Sandman/Sandman",
        "Inaros",
        [2110, 0, 240, 100],
        [2310, 0, 240, 150],
    ), // inaros
    (
        "/Lotus/Powersuits/Saryn/Saryn",
        "Saryn",
        [365, 270, 240, 175],
        [465, 370, 240, 225],
    ), // saryn
    (
        "/Lotus/Powersuits/Saryn/SarynPrime",
        "Saryn Prime",
        [365, 270, 315, 200],
        [465, 370, 315, 300],
    ), // saryn
    (
        "/Lotus/Powersuits/Sentient/CalibanPrime",
        "Caliban Prime",
        [270, 640, 290, 175],
        [370, 740, 290, 225],
    ), // caliban
    (
        "/Lotus/Powersuits/Sentient/Sentient",
        "Caliban",
        [270, 550, 290, 140],
        [370, 650, 290, 190],
    ), // caliban
    (
        "/Lotus/Powersuits/SiriusOrion/SiriusSuit",
        "Sirius & Orion",
        [475, 355, 160, 200],
        [575, 455, 160, 250],
    ), // sirius-orion
    (
        "/Lotus/Powersuits/Temple/Temple",
        "Temple",
        [405, 225, 325, 165],
        [505, 325, 325, 215],
    ), // temple
    (
        "/Lotus/Powersuits/Tengu/Tengu",
        "Zephyr",
        [455, 455, 105, 100],
        [555, 555, 105, 150],
    ), // zephyr
    (
        "/Lotus/Powersuits/Tengu/ZephyrPrime",
        "Zephyr Prime",
        [455, 455, 135, 175],
        [555, 555, 135, 225],
    ), // zephyr
    (
        "/Lotus/Powersuits/Trapper/Trapper",
        "Vauban",
        [270, 180, 160, 175],
        [370, 280, 160, 225],
    ), // vauban
    (
        "/Lotus/Powersuits/Trapper/TrapperPrime",
        "Vauban Prime",
        [270, 270, 210, 175],
        [370, 370, 210, 225],
    ), // vauban
    (
        "/Lotus/Powersuits/Trinity/Trinity",
        "Trinity",
        [270, 270, 105, 175],
        [370, 370, 105, 225],
    ), // trinity
    (
        "/Lotus/Powersuits/Trinity/TrinityPrime",
        "Trinity Prime",
        [270, 455, 135, 175],
        [370, 555, 135, 225],
    ), // trinity
    (
        "/Lotus/Powersuits/Volt/Volt",
        "Volt",
        [270, 455, 105, 100],
        [370, 555, 105, 150],
    ), // volt
    (
        "/Lotus/Powersuits/Volt/VoltPrime",
        "Volt Prime",
        [270, 455, 135, 200],
        [370, 555, 135, 300],
    ), // volt
    (
        "/Lotus/Powersuits/Werewolf/VorunaPrime",
        "Voruna Prime",
        [455, 270, 265, 130],
        [555, 370, 265, 180],
    ), // voruna
    (
        "/Lotus/Powersuits/Werewolf/Werewolf",
        "Voruna",
        [455, 270, 200, 100],
        [555, 370, 200, 150],
    ), // voruna
    (
        "/Lotus/Powersuits/Wisp/Wisp",
        "Wisp",
        [270, 180, 185, 200],
        [370, 280, 185, 300],
    ), // wisp
    (
        "/Lotus/Powersuits/Wisp/WispPrime",
        "Wisp Prime",
        [270, 270, 210, 200],
        [370, 370, 210, 300],
    ), // wisp
    (
        "/Lotus/Powersuits/Wraith/SevagothPrime",
        "Sevagoth Prime",
        [270, 270, 185, 175],
        [370, 370, 185, 225],
    ), // sevagoth
    (
        "/Lotus/Powersuits/Wraith/Wraith",
        "Sevagoth",
        [270, 235, 160, 140],
        [370, 335, 160, 190],
    ), // sevagoth
    (
        "/Lotus/Powersuits/Yareli/Yareli",
        "Yareli",
        [270, 455, 105, 200],
        [370, 555, 105, 300],
    ), // yareli
    (
        "/Lotus/Powersuits/Yareli/YareliPrime",
        "Yareli Prime",
        [270, 550, 105, 215],
        [370, 650, 105, 315],
    ), // yareli
    (
        "/Lotus/Powersuits/YinYang/EquinoxPrime",
        "Equinox Prime",
        [365, 270, 160, 200],
        [465, 370, 160, 250],
    ), // equinox
    (
        "/Lotus/Powersuits/YinYang/YinYang",
        "Equinox",
        [270, 270, 135, 175],
        [370, 370, 135, 225],
    ), // equinox
];

pub fn ranked(item: &CatalogItem, rank: u64) -> Option<FrameStats> {
    if item.category != "Warframes" || !matches!(rank, 0 | 30) {
        return None;
    }
    let base = [
        item.data["health"].as_f64()?,
        item.data["shield"].as_f64()?,
        item.data["armor"].as_f64()?,
        item.data["power"].as_f64()?,
    ];
    if !base.iter().all(|v| v.is_finite() && *v >= 0.0) {
        return None;
    }
    let values = if rank == 0 {
        base
    } else {
        let row = FRAMES.iter().find(|r| r.0 == item.id && r.1 == item.name)?;
        if base != row.2.map(f64::from) {
            return None;
        }
        row.3.map(f64::from)
    };
    Some(FrameStats {
        health: values[0],
        shield: values[1],
        armor: values[2],
        power: values[3],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn item(row: &Record) -> CatalogItem {
        CatalogItem {
            id: row.0.into(),
            name: row.1.into(),
            name_ru: String::new(),
            category: "Warframes".into(),
            description: String::new(),
            description_ru: String::new(),
            data: json!({"health": row.2[0], "shield": row.2[1], "armor": row.2[2], "power": row.2[3]}),
        }
    }

    #[test]
    fn exact_rank_endpoints_include_exceptions() {
        for (name, want) in [
            ("Excalibur", [370, 370, 240, 150]),
            ("Volt Prime", [370, 555, 135, 300]),
            ("Nidus", [775, 0, 450, 150]),
            ("Hildryn", [280, 1780, 315, 0]),
            ("Xaku", [359, 329, 146, 230]),
            ("Lavos", [740, 370, 675, 0]),
            ("Jade", [465, 550, 135, 200]),
        ] {
            let frame = item(FRAMES.iter().find(|r| r.1 == name).unwrap());
            let got = ranked(&frame, 30).unwrap();
            assert_eq!(
                [got.health, got.shield, got.armor, got.power],
                want.map(f64::from),
                "{name}"
            );
        }
    }

    #[test]
    fn stale_identity_or_intermediate_rank_is_not_guessed() {
        let mut frame = item(FRAMES.iter().find(|r| r.1 == "Excalibur").unwrap());
        assert_eq!(ranked(&frame, 0).unwrap().health, 270.0);
        assert!(ranked(&frame, 15).is_none());
        frame.data["health"] = 271.into();
        assert!(ranked(&frame, 30).is_none());
        frame.data["health"] = 270.into();
        frame.id = "unverified".into();
        assert!(ranked(&frame, 30).is_none());
    }
}
