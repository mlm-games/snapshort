//! Downloadable royalty-free sound effects catalogue (Wikimedia Commons).
//!
//! Files are fetched on demand from their pinned Commons URLs, verified by
//! byte size, and cached next to the user's media (OPFS on web, the data
//! dir on desktop). Licence and creator travel with every entry.

#[derive(Debug, Clone, Copy)]
pub struct SoundEntry {
    pub id: &'static str,
    pub name: &'static str,
    pub category: &'static str,
    /// Stored file name (`<id>.ogg`).
    pub file: &'static str,
    pub url: &'static str,
    pub size_bytes: u64,
    pub license: &'static str,
    /// Creator credit line (empty for public-domain uploads without one).
    pub credit: &'static str,
}

pub const SOUNDS: &[SoundEntry] = &[
    SoundEntry {
        id: "rain-thunder",
        name: "Rain and thunder",
        category: "Weather",
        file: "rain-thunder.ogg",
        url: "https://upload.wikimedia.org/wikipedia/commons/a/ab/Rain_and_thunder_%2801%29.ogg",
        size_bytes: 198_976,
        license: "CC BY-SA 3.0",
        credit: "Bidgee",
    },
    SoundEntry {
        id: "thunder-01",
        name: "Thunder",
        category: "Weather",
        file: "thunder-01.ogg",
        url: "https://upload.wikimedia.org/wikipedia/commons/f/fa/Thunder_01.ogg",
        size_bytes: 411_421,
        license: "CC BY-SA 4.0",
        credit: "Amuzujoe",
    },
    SoundEntry {
        id: "wind-blowing",
        name: "Wind blowing",
        category: "Weather",
        file: "wind-blowing.ogg",
        url: "https://upload.wikimedia.org/wikipedia/commons/b/b7/Wind_blowing.ogg",
        size_bytes: 399_196,
        license: "CC BY-SA 4.0",
        credit: "Ceentia",
    },
    SoundEntry {
        id: "birds-garden",
        name: "Birds in garden",
        category: "Nature",
        file: "birds-garden.ogg",
        url: "https://upload.wikimedia.org/wikipedia/commons/8/80/Birds_singing_in_garden.ogg",
        size_bytes: 684_932,
        license: "Public domain",
        credit: "ezwa",
    },
    SoundEntry {
        id: "bird-singing",
        name: "Birdsong",
        category: "Nature",
        file: "bird-singing.ogg",
        url: "https://upload.wikimedia.org/wikipedia/commons/4/42/Bird_singing.ogg",
        size_bytes: 808_498,
        license: "Public domain",
        credit: "jc",
    },
    SoundEntry {
        id: "applause",
        name: "Applause",
        category: "Crowd",
        file: "applause.ogg",
        url: "https://upload.wikimedia.org/wikipedia/commons/a/a3/Slow_starting_applause.ogg",
        size_bytes: 1_413_367,
        license: "Public domain",
        credit: "",
    },
    SoundEntry {
        id: "city-street",
        name: "City street",
        category: "City",
        file: "city-street.ogg",
        url: "https://upload.wikimedia.org/wikipedia/commons/5/5d/Sunday_in_the_city_street_noise1.ogg",
        size_bytes: 3_419_087,
        license: "Public domain",
        credit: "",
    },
    SoundEntry {
        id: "fire-crackle",
        name: "Fire crackling",
        category: "Fire",
        file: "fire-crackle.ogg",
        url: "https://upload.wikimedia.org/wikipedia/commons/8/80/Bones_breaking_wood_fire_ice_crackling.ogg",
        size_bytes: 2_401_748,
        license: "Public domain",
        credit: "",
    },
];

pub fn find_sound(id: &str) -> Option<&'static SoundEntry> {
    SOUNDS.iter().find(|s| s.id == id)
}

pub fn sound_by_file(file: &str) -> Option<&'static SoundEntry> {
    SOUNDS.iter().find(|s| s.file == file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalogue_ids_and_files_are_unique() {
        for (i, a) in SOUNDS.iter().enumerate() {
            assert!(SOUNDS.iter().skip(i + 1).all(|b| b.id != a.id));
            assert!(SOUNDS.iter().skip(i + 1).all(|b| b.file != a.file));
            assert!(a.url.starts_with("https://upload.wikimedia.org/"));
            assert!(a.size_bytes > 0);
            assert_eq!(find_sound(a.id).map(|s| s.id), Some(a.id));
            assert_eq!(sound_by_file(a.file).map(|s| s.id), Some(a.id));
        }
    }
}
