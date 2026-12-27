//! Finds the chestplate hidden inside an armored elytra.
//!
//! PaperTweaks (VanillaTweaks) keeps the whole chestplate as a serialized byte array under
//! `custom_data`, and names it in a lore line. Both are flattened to one text and searched, so
//! datapack versions that keep the chestplate as plain NBT work too.

/// What the chestplate layer needs to know about the chestplate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chest {
    /// The equipment texture's name (`netherite`, `gold`...).
    pub material: &'static str,
    /// Leather's colour, `0xRRGGBB`.
    pub dye: u32,
    /// The trim's sprite: the game makes it from its own files (`atlases/blocks.json`).
    pub trim: Option<String>,
    pub glint: bool,
}

/// Undyed leather (`DyedItemColor.LEATHER_COLOR`).
const LEATHER: u32 = 0xA0_6540;

/// Item name, texture name.
const MATERIALS: [(&str, &str); 8] = [
    ("leather", "leather"),
    ("chainmail", "chainmail"),
    ("copper", "copper"),
    ("iron", "iron"),
    ("golden", "gold"),
    ("diamond", "diamond"),
    ("netherite", "netherite"),
    ("turtle", "turtle_scute"),
];
const PATTERNS: [&str; 18] = [
    "bolt", "coast", "dune", "eye", "flow", "host", "raiser", "rib", "sentry", "shaper",
    "silence", "snout", "spire", "tide", "vex", "ward", "wayfinder", "wild",
];
const PALETTES: [&str; 11] = [
    "amethyst", "copper", "diamond", "emerald", "gold", "iron", "lapis", "netherite", "quartz",
    "redstone", "resin",
];

impl Chest {
    /// The chestplate's item id.
    pub fn item(&self) -> String {
        let name = MATERIALS.iter().find(|m| m.1 == self.material).map_or("iron", |m| m.0);
        format!("minecraft:{name}_chestplate")
    }
}

fn is_id(c: char) -> bool {
    c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == ':'
}

/// The identifier that follows `key`, without `minecraft:`.
fn id_after<'t>(text: &'t str, key: &str) -> Option<&'t str> {
    let rest = &text[text.find(key)? + key.len()..];
    let rest = &rest[rest.find(|c: char| c.is_ascii_lowercase())?..];
    let end = rest.find(|c| !is_id(c)).unwrap_or(rest.len());
    let id = &rest[..end];
    Some(id.strip_prefix("minecraft:").unwrap_or(id))
}

fn dye(text: &str) -> Option<u32> {
    let rest = &text[text.find("dyed_color")? + "dyed_color".len()..];
    let start = rest.find(|c: char| c.is_ascii_digit())?;
    if start > 40 {
        return None;
    }
    let negative = rest[..start].ends_with('-');
    let digits = &rest[start..];
    let end = digits.find(|c: char| !c.is_ascii_digit()).unwrap_or(digits.len());
    let value: i64 = digits[..end].parse().ok()?;
    let value = if negative { -value } else { value };
    Some((value as u32) & 0xFF_FFFF)
}

pub fn chest(text: &str) -> Option<Chest> {
    piece(text, "_chestplate")
}

/// The first armour named in `text` whose item id ends in `kind`.
pub fn piece(text: &str, kind: &str) -> Option<Chest> {
    let material = text.match_indices(kind).find_map(|(at, _)| {
        let head = &text[..at];
        MATERIALS.iter().find(|(item, _)| head.ends_with(item)).map(|m| m.1)
    })?;
    let trim = || {
        let trim = &text[text.find("trim")?..];
        let palette = PALETTES.into_iter().find(|p| id_after(trim, "material") == Some(p))?;
        let pattern = PATTERNS.into_iter().find(|p| id_after(trim, "pattern") == Some(p))?;
        // Vanilla's `trim_overrides`: a trim of the armour's own material is darker.
        let darker = if palette == material { "_darker" } else { "" };
        Some(format!("trims/entity/humanoid/{pattern}_{palette}{darker}"))
    };
    Some(Chest {
        material,
        dye: dye(text).unwrap_or(LEATHER),
        trim: trim(),
        glint: text.contains("minecraft:enchantments"),
    })
}

/// Reads what the server plugin sends: every player wearing an armored elytra, by network id, with
/// the bytes its elytra keeps the chestplate as. `None` if the message isn't whole.
///
/// All big-endian: version `1` (u8), count (u16), then for each its id (u32), length (u32), bytes.
pub fn players(mut data: &[u8]) -> Option<Vec<(u32, Chest)>> {
    fn take<'d>(data: &mut &'d [u8], n: usize) -> Option<&'d [u8]> {
        let (head, rest) = data.split_at_checked(n)?;
        *data = rest;
        Some(head)
    }
    fn number(data: &mut &[u8], n: usize) -> Option<u32> {
        Some(take(data, n)?.iter().fold(0, |v, b| v << 8 | u32::from(*b)))
    }
    if number(&mut data, 1)? != 1 {
        return None;
    }
    let mut out = Vec::new();
    for _ in 0..number(&mut data, 2)? {
        let id = number(&mut data, 4)?;
        let len = usize::try_from(number(&mut data, 4)?).ok()?;
        let text: String = take(&mut data, len)?.iter().map(|b| char::from(*b)).collect();
        // One this mod can't read must not hide the others.
        if let Some(chest) = chest(&text) {
            out.push((id, chest));
        }
    }
    data.is_empty().then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn papertweaks_bytes() {
        let c = chest(
            "\u{ac}\u{ed}..t\0\u{1d}minecraft:netherite_chestplate..t\0\u{16}minecraft:enchantmentst\0{\"minecraft:mending\":1}\
             t\0\u{e}minecraft:trimt\0*{material:\"minecraft:amethyst\",pattern:\"minecraft:flow\"}",
        )
        .unwrap();
        assert_eq!(c.material, "netherite");
        assert_eq!(c.trim.as_deref(), Some("trims/entity/humanoid/flow_amethyst"));
        assert!(c.glint);
        assert_eq!(c.item(), "minecraft:netherite_chestplate");
    }
    fn message(players: &[(u32, &[u8])]) -> Vec<u8> {
        let mut m = vec![1];
        m.extend((players.len() as u16).to_be_bytes());
        for (id, bytes) in players {
            m.extend(id.to_be_bytes());
            m.extend((bytes.len() as u32).to_be_bytes());
            m.extend(*bytes);
        }
        m
    }
    #[test]
    fn players_message() {
        let m = message(&[
            (7, b"\xac\xed\0\x1dminecraft:netherite_chestplate"),
            (8, b"nothing known"),
            (70_000, b"minecraft:iron_chestplate minecraft:enchantments"),
        ]);
        let got = players(&m).unwrap();
        assert_eq!(got.len(), 2);
        assert_eq!((got[0].0, got[0].1.material, got[0].1.glint), (7, "netherite", false));
        assert_eq!((got[1].0, got[1].1.material, got[1].1.glint), (70_000, "iron", true));
        assert_eq!(players(&message(&[])), Some(vec![]));
        // Cut short anywhere, too long, another version, an absurd length.
        for end in 0..m.len() {
            assert_eq!(players(&m[..end]), None);
        }
        assert_eq!(players(&[&m[..], &[0]].concat()), None);
        assert_eq!(players(&[2, 0, 0]), None);
        assert_eq!(players(&[1, 0, 1, 0, 0, 0, 7, 255, 255, 255, 255, 1]), None);
    }
    #[test]
    fn helmet() {
        let c = piece("minecraft:diamond_helmet minecraft:trim:material:minecraft:emerald pattern:minecraft:ward ", "_helmet").unwrap();
        assert_eq!((c.material, c.trim.as_deref()), ("diamond", Some("trims/entity/humanoid/ward_emerald")));
        assert_eq!(piece("minecraft:turtle_helmet ", "_helmet").unwrap().material, "turtle_scute");
        assert_eq!(piece("minecraft:carved_pumpkin ", "_helmet"), None);
    }
    #[test]
    fn lore_only_and_names() {
        let c = chest("extra:translate:item.minecraft.golden_chestplate ").unwrap();
        assert_eq!((c.material, c.dye, c.glint, c.trim), ("gold", LEATHER, false, None));
        assert_eq!(chest("+ Elytra"), None);
        assert_eq!(chest("my_chestplate"), None);
    }
    #[test]
    fn same_material_trim_is_darker_and_dye() {
        let c = chest("gold golden_chestplate trim material:minecraft:gold pattern:minecraft:eye").unwrap();
        assert_eq!(c.trim.as_deref(), Some("trims/entity/humanoid/eye_gold_darker"));
        let c = chest("leather_chestplate minecraft:dyed_colort\0\u{7}1908001 ").unwrap();
        assert_eq!(c.dye, 1_908_001);
        assert_eq!(chest("leather_chestplate dyed_color:-1 ").unwrap().dye, 0xFF_FFFF);
    }
}
