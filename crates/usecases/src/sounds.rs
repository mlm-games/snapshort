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
    SoundEntry {
        id: "wilhelm-scream",
        name: "Wilhelm scream",
        category: "Effects",
        file: "wilhelm-scream.ogg",
        url: "https://upload.wikimedia.org/wikipedia/commons/d/d9/Wilhelm_Scream.ogg",
        size_bytes: 48_391,
        license: "CC0",
        credit: "likely Sheb Wooley",
    },
    SoundEntry {
        id: "camera-shutter",
        name: "Camera shutter",
        category: "Effects",
        file: "camera-shutter.ogg",
        url: "https://upload.wikimedia.org/wikipedia/commons/e/e6/Holga_shutter.ogg",
        size_bytes: 25_054,
        license: "CC BY-SA 3.0",
        credit: "Doitashimashite",
    },
    SoundEntry {
        id: "dog-bark",
        name: "Dog bark",
        category: "Animals",
        file: "dog-bark.ogg",
        url: "https://upload.wikimedia.org/wikipedia/commons/a/a2/Barking_of_a_dog.ogg",
        size_bytes: 82_638,
        license: "CC BY-SA 3.0",
        credit: "Amada44",
    },
    SoundEntry {
        id: "bicycle-bell",
        name: "Bicycle bell",
        category: "Effects",
        file: "bicycle-bell.ogg",
        url: "https://upload.wikimedia.org/wikipedia/commons/f/f7/Ding_Dong_Bicycle_Bell_A.ogg",
        size_bytes: 40_884,
        license: "CC BY-SA 4.0",
        credit: "TeWeBs",
    },
    SoundEntry {
        id: "typing",
        name: "Typing",
        category: "Everyday",
        file: "typing.ogg",
        url: "https://upload.wikimedia.org/wikipedia/commons/4/4f/Typing_-_Model_F_122_1984.ogg",
        size_bytes: 176_541,
        license: "CC0",
        credit: "Raymangold22",
    },
    SoundEntry {
        id: "door-slam",
        name: "Door slam",
        category: "Impacts",
        file: "door-slam.wav",
        url: "https://upload.wikimedia.org/wikipedia/commons/d/d2/Slam_closet_door_%28Gravity_Sound%29.wav",
        size_bytes: 530_988,
        license: "CC BY 4.0",
        credit: "Gravity Sound",
    },
    SoundEntry {
        id: "glass-breaking",
        name: "Glass breaking",
        category: "Impacts",
        file: "glass-breaking.wav",
        url: "https://upload.wikimedia.org/wikipedia/commons/a/af/Glass_breaking_%28Gravity_Sound%29.wav",
        size_bytes: 394_304,
        license: "CC BY 4.0",
        credit: "Gravity Sound",
    },
    SoundEntry {
        id: "pebble-waves",
        name: "Waves on a pebble beach",
        category: "Nature",
        file: "pebble-waves.ogg",
        url: "https://upload.wikimedia.org/wikipedia/commons/7/73/On_a_pebble_beach.ogg",
        size_bytes: 1_202_713,
        license: "Public domain",
        credit: "ezwa",
    },
    SoundEntry {
        id: "laughter",
        name: "Laughter",
        category: "Crowd",
        file: "laughter.ogg",
        url: "https://upload.wikimedia.org/wikipedia/commons/e/eb/Small_group_laughter.ogg",
        size_bytes: 76_134,
        license: "CC BY 3.0",
        credit: "Ch0cchi",
    },
    SoundEntry {
        id: "water-splashes",
        name: "Water splashes",
        category: "Nature",
        file: "water-splashes.ogg",
        url: "https://upload.wikimedia.org/wikipedia/commons/8/83/Bathtub_water_splashes.ogg",
        size_bytes: 768_038,
        license: "Public domain",
        credit: "gradha",
    },
    SoundEntry {
        id: "cat-meow",
        name: "Cat meow",
        category: "Animals",
        file: "cat-meow.ogg",
        url: "https://upload.wikimedia.org/wikipedia/commons/5/53/Felis_silvestris_catus_meows.ogg",
        size_bytes: 212_982,
        license: "CC BY-SA 3.0",
        credit: "Tobias Puderer",
    },
    SoundEntry {
        id: "toy-siren",
        name: "Toy siren",
        category: "Effects",
        file: "toy-siren.ogg",
        url: "https://upload.wikimedia.org/wikipedia/commons/a/ac/Toy_siren_alarm.ogg",
        size_bytes: 465_406,
        license: "Public domain",
        credit: "stephan",
    },
    SoundEntry {
        id: "explosion",
        name: "Explosion",
        category: "Impacts",
        file: "explosion.ogg",
        url: "https://upload.wikimedia.org/wikipedia/commons/3/37/Explosion_10.ogg",
        size_bytes: 24_083,
        license: "Public domain",
        credit: "tcpp",
    },
    SoundEntry {
        id: "drum-roll",
        name: "Drum roll",
        category: "Effects",
        file: "drum-roll.ogg",
        url: "https://upload.wikimedia.org/wikipedia/commons/c/c4/Drum_Roll_Intro.ogg",
        size_bytes: 75_546,
        license: "CC0",
        credit: "Iwan Sounds and DIY",
    },
    SoundEntry {
        id: "sonic-boom",
        name: "Sonic boom",
        category: "Impacts",
        file: "sonic-boom.ogg",
        url: "https://upload.wikimedia.org/wikipedia/commons/d/df/Sonic-boom-massive-sound.ogg",
        size_bytes: 125_970,
        license: "CC BY 3.0",
        credit: "AirMan",
    },
    SoundEntry {
        id: "telephone-ring",
        name: "Telephone ring",
        category: "Everyday",
        file: "telephone-ring.ogg",
        url: "https://upload.wikimedia.org/wikipedia/commons/a/a6/Australia_ringing_tone.ogg",
        size_bytes: 29_463,
        license: "CC BY-SA 4.0",
        credit: "HandIsNotNookls",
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
