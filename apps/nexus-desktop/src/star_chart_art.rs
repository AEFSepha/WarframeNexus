//! Independent, original procedural region artwork.
//!
//! The generator is scripts/generate-star-chart-art.py. Artwork is never a
//! source of routes, locations, availability or other catalogue facts. Small
//! overview textures and larger region textures are decoded lazily, cached by
//! name and resolution, and drawn with one GPU image instead of many paths.
use gpui::{Bounds, Corners, Pixels, Point, RenderImage, Window, point, px, size};
use std::{
    cell::RefCell,
    collections::{HashMap, VecDeque},
    sync::Arc,
};

const EXTENT: f32 = 1.48;
const LARGE_RADIUS: f32 = 38.;

#[derive(Clone, Copy)]
pub(super) struct Celestial {
    pub(super) radius: f32,
    key: &'static str,
    small: &'static [u8],
    large: &'static [u8],
}

macro_rules! asset {
    ($key:literal, $radius:literal) => {
        Celestial {
            radius: $radius,
            key: $key,
            small: include_bytes!(concat!("../../../assets/star-chart/", $key, "-small.png")),
            large: include_bytes!(concat!("../../../assets/star-chart/", $key, ".png")),
        }
    };
}

pub(super) fn celestial(name: &str) -> Celestial {
    match name {
        "Mercury" => asset!("mercury", 12.),
        "Venus" => asset!("venus", 16.),
        "Earth" => asset!("earth", 18.),
        "Mars" => asset!("mars", 15.),
        "Lua" => asset!("lua", 12.),
        "Phobos" => asset!("phobos", 10.),
        "Deimos" => asset!("deimos", 15.),
        "Ceres" => asset!("ceres", 12.),
        "Jupiter" => asset!("jupiter", 26.),
        "Europa" => asset!("europa", 12.),
        "Saturn" => asset!("saturn", 21.),
        "Uranus" => asset!("uranus", 20.),
        "Neptune" => asset!("neptune", 19.),
        "Pluto" => asset!("pluto", 10.),
        "Sedna" => asset!("sedna", 11.),
        "Eris Mortem" => asset!("eris-mortem", 12.),
        "Kuva Fortress" => asset!("kuva-fortress", 14.),
        "Void" => asset!("void", 16.),
        "Fornax" => asset!("fornax", 26.),
        "Perita" => asset!("perita", 20.),
        "Hollvania" | "Höllvania" => asset!("hollvania", 17.),
        "Dark Refractory, Deimos" => asset!("dark-refractory", 17.),
        "Duviri" => asset!("duviri", 17.),
        "Zariman" => asset!("zariman", 17.),
        _ => asset!("unknown", 16.),
    }
}

#[derive(Default)]
struct ArtworkCache {
    images: HashMap<(&'static str, bool), Arc<RenderImage>>,
    recent_full: VecDeque<&'static str>,
}

thread_local! {
    static ART_CACHE: RefCell<ArtworkCache> = RefCell::new(ArtworkCache::default());
}

fn decoded(material: Celestial, large: bool, window: &mut Window) -> Option<Arc<RenderImage>> {
    ART_CACHE.with(|cache| {
        let key = (material.key, large);
        let mut cache = cache.borrow_mut();
        let image = if let Some(cached) = cache.images.get(&key) {
            cached.clone()
        } else {
            let bytes = if large {
                material.large
            } else {
                material.small
            };
            let mut raster = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
                .ok()?
                .into_rgba8();
            // GPUI RenderImage requires BGRA, not RGBA.
            for pixel in raster.as_chunks_mut::<4>().0 {
                pixel.swap(0, 2);
            }
            let image = Arc::new(RenderImage::new(vec![image::Frame::new(raster)]));
            cache.images.insert(key, image.clone());
            image
        };
        // Overview thumbnails and four recently used full-size scenes remain in
        // cache. Eviction releases both the CPU raster and current GPU atlas tile.
        if large {
            cache.recent_full.retain(|name| *name != material.key);
            cache.recent_full.push_back(material.key);
            if cache.recent_full.len() > 4
                && let Some(old) = cache.recent_full.pop_front()
                && let Some(evicted) = cache.images.remove(&(old, true))
            {
                let _ = window.drop_image(evicted);
            }
        }
        Some(image)
    })
}

pub(super) fn paint_celestial(
    window: &mut Window,
    center: Point<Pixels>,
    r: f32,
    material: Celestial,
) {
    if r < 1. {
        return;
    }
    let Some(art) = decoded(material, r >= LARGE_RADIUS, window) else {
        super::paint_disk(window, center, r, 0x52666eff);
        return;
    };
    let extent = r * EXTENT;
    let bounds = Bounds {
        origin: point(center.x - px(extent), center.y - px(extent)),
        size: size(px(extent * 2.), px(extent * 2.)),
    };
    let _ = window.paint_image(bounds, bounds, Corners::default(), art, 0, false);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn original_art_is_distinct_and_has_two_offline_resolution_tiers() {
        let names = [
            "Mercury",
            "Venus",
            "Earth",
            "Mars",
            "Lua",
            "Phobos",
            "Deimos",
            "Ceres",
            "Jupiter",
            "Europa",
            "Saturn",
            "Uranus",
            "Neptune",
            "Pluto",
            "Sedna",
            "Eris Mortem",
            "Kuva Fortress",
            "Void",
            "Fornax",
            "Perita",
            "Hollvania",
            "Dark Refractory, Deimos",
            "Duviri",
            "Zariman",
        ];
        let mut keys = BTreeSet::new();
        for name in names {
            let material = celestial(name);
            assert!(keys.insert(material.key), "{name} uses duplicate artwork");
            for (bytes, expected) in [(material.small, 96), (material.large, 640)] {
                let img = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
                    .expect("embedded artwork decodes")
                    .into_rgba8();
                assert_eq!(img.dimensions(), (expected, expected));
                assert!(
                    img.pixels().any(|p| p[3] == 0),
                    "{name} lacks transparent margin"
                );
                assert!(img.pixels().any(|p| p[3] >= 180), "{name} artwork is empty");
            }
        }
        assert_eq!(keys.len(), 24);
        assert_eq!(celestial("Höllvania").key, celestial("Hollvania").key);
        assert_eq!(celestial("Future region").key, "unknown");
    }

    #[test]
    fn full_globes_have_real_centres_and_eris_has_no_solid_sphere() {
        let sample = |name| {
            let material = celestial(name);
            image::load_from_memory_with_format(material.large, image::ImageFormat::Png)
                .unwrap()
                .into_rgba8()
        };
        let earth = sample("Earth");
        let fornax = sample("Fornax");
        assert_eq!(earth.get_pixel(320, 320)[3], 255);
        assert_eq!(
            fornax.get_pixel(320, 320)[3],
            255,
            "Fornax must not be a hollow ring"
        );
        assert_ne!(earth.get_pixel(320, 320), fornax.get_pixel(320, 320));
        // The middle of Eris is a translucent debris field rather than a solid
        // disc. Exact centre pixels may overlap small decorative fragments.
        let eris = sample("Eris Mortem");
        let translucent = (280..360)
            .flat_map(|x| (280..360).map(move |y| (x, y)))
            .filter(|&(x, y)| eris.get_pixel(x, y)[3] < 180)
            .count();
        assert!(translucent > 5_000);
    }
}
