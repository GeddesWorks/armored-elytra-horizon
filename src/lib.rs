//! Shows the chestplate that is merged into an armored elytra, together with the wings.
//!
//! A Horizon port of the Java mod Armored Elytra by MrMelon54
//! (https://github.com/mrmelon54/armored_elytra). GPL-3.0-only, see LICENSE.
mod parse;

use mod_api::*;
use parse::Chest;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

const ID: &str = "armored_elytra";
const ELYTRA: &str = "minecraft:elytra";
const CHESTPLATE: &str = "chestplate";
const ICON: &str = "icon";
const OTHERS: &str = "others";
/// The channel the server's ArmoredElytraSync plugin sends other players' chestplates on. A mod
/// can read only its own player's equipment.
const CHANNEL: &str = "armored_elytra:players";
/// What a tick reads for the frames after it: a layer has no `Host`.
#[derive(Default)]
struct Shared {
    /// This player's network id and the chestplate in their elytra.
    worn: Mutex<Option<(u32, Chest)>>,
    /// The chestplates the server named, by network id.
    others: Mutex<HashMap<u32, Chest>>,
    show_others: AtomicBool,
    wide: Mutex<Option<ModelPart>>,
    slim: Mutex<Option<ModelPart>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Default)]
pub struct Mod {
    shared: Arc<Shared>,
}

/// Every string, number and byte array under `tag`, as one searchable text.
fn flatten(tag: &Tag, out: &mut String, depth: u32) {
    if depth > 24 || out.len() > 200_000 {
        return;
    }
    match tag {
        Tag::Compound(map) => {
            for (key, value) in map {
                let _ = write!(out, "{}:", key.to_string().unwrap_or_default());
                flatten(value, out, depth + 1);
            }
        }
        Tag::List(list) => {
            for value in list {
                flatten(value, out, depth + 1);
            }
        }
        Tag::String(s) => {
            let _ = write!(out, "{} ", s.to_string().unwrap_or_default());
        }
        Tag::ByteArray(bytes) => out.extend(bytes.iter().map(|b| char::from(*b as u8))),
        Tag::Int(v) => {
            let _ = write!(out, "{v} ");
        }
        _ => {}
    }
}

fn hidden_chest(stack: &ItemStack) -> Option<Chest> {
    let nbt = stack.components()?.as_nbt();
    let mut text = String::new();
    for (key, value) in nbt {
        let key = key.to_string().unwrap_or_default();
        if key == "minecraft:custom_data" || key == "minecraft:lore" {
            flatten(value, &mut text, 0);
        }
    }
    parse::chest(&text)
}

struct Layer {
    shared: Arc<Shared>,
    slim: bool,
}

impl EntityRenderLayer for Layer {
    fn submit(
        &self,
        entity: &EntityRenderState,
        parts: Option<&PosedParts>,
        draw: &mut dyn BlockEntityDrawContext,
    ) -> Result<(), String> {
        let Some(parts) = parts else {
            return Ok(());
        };
        if let Some((_, chest)) = lock(&self.shared.worn).as_ref().filter(|w| w.0 == entity.id) {
            return self.shared.draw_chest(chest, parts, self.slim, draw);
        }
        if !self.shared.show_others.load(Ordering::Relaxed) {
            return Ok(());
        }
        match lock(&self.shared.others).get(&entity.id) {
            Some(chest) => self.shared.draw_chest(chest, parts, self.slim, draw),
            None => Ok(()),
        }
    }
}

impl Shared {
    /// A chestplate on a player's posed `parts`.
    fn draw_chest(
        &self,
        chest: &Chest,
        parts: &PosedParts,
        slim: bool,
        draw: &mut dyn BlockEntityDrawContext,
    ) -> Result<(), String> {
        let mut model = lock(if slim { &self.slim } else { &self.wide });
        let Some(model) = model.as_mut() else {
            return Ok(());
        };
        for (part, name) in [
            (HumanoidPart::Body, "body"),
            (HumanoidPart::RightArm, "right_arm"),
            (HumanoidPart::LeftArm, "left_arm"),
        ] {
            if let (Some(posed), Some(child)) = (parts.get(part), model.get_child_mut(name)) {
                child.load_pose(posed.pose);
            }
        }
        draw.push();
        draw.model_frame();
        let drawn = draw_armor(model, chest, draw);
        draw.pop();
        drawn
    }
}

fn draw_armor(
    model: &ModelPart,
    armor: &Chest,
    draw: &mut dyn BlockEntityDrawContext,
) -> Result<(), String> {
    let leather = armor.material == "leather";
    let tint = if leather { armor.dye } else { 0xFF_FFFF };
    draw.set_glint(armor.glint);
    let base = format!("entity/equipment/humanoid/{}", armor.material);
    let mut drawn = draw.model_part(model, &base, tint);
    if leather {
        drawn &= draw.model_part(model, "entity/equipment/humanoid/leather_overlay", 0xFF_FFFF);
    }
    draw.set_glint(false);
    if let Some(trim) = &armor.trim {
        drawn &= draw.model_part(model, trim, 0xFF_FFFF);
    }
    if drawn { Ok(()) } else { Err(format!("missing a texture for {armor:?}")) }
}

/// A small chestplate in the corner of an armored elytra's icon.
struct Icon;

#[mod_api::horizon_part]
impl ItemPart for Icon {
    fn item_decorations(&self, host: &dyn ClientHost, event: &mut ItemDecorationsEvent<'_>) {
        if host.setting_bool(ICON) == Some(false) {
            return;
        }
        if let Some(item) = hidden_chest(event.stack)
            .and_then(|c| host.item_key(&Identifier::parse(&c.item()).ok()?))
         {
            event.draw.item(item, [event.x - 1.0, event.y - 1.0], 9.0);
        }
    }
}

#[mod_api::horizon_mod]
impl Hooks for Mod {
    fn register(&self, registrar: &mut dyn Registrar, _: &RegistrationContext) {
        for key in [CHESTPLATE, OTHERS, ICON] {
            let label = format!("{ID}.setting.{key}");
            let _ = registrar.register_setting(SettingSpec::toggle(key, label, true));
        }
        let elytra = registrar.item_key(ELYTRA);
        registrar.item_part(elytra, Icon);
    }

    fn register_entity_layers(
        &self,
        _: &RegistrationContext,
        event: &mut RegisterEntityLayersEvent<'_>,
    ) {
        // A reload can change the models: bake them again.
        for model in [&self.shared.wide, &self.shared.slim] {
            *lock(model) = None;
        }
        for (target, slim) in [(PlayerModel::Wide, false), (PlayerModel::Slim, true)] {
            let layer = Arc::new(Layer { shared: self.shared.clone(), slim });
            let _ = event.layers.add(LayerTarget::Player(target), layer);
        }
    }

    /// The server sends the whole list each time it changes, and once to a player who joins.
    fn client_packet(&self, host: &mut dyn ClientHost, event: &mut ClientPacketEvent) {
        let Some(payload) = &event.packet.custom_payload else {
            // The first packet of a session: ids of the last server mean nothing here.
            if event.packet.id.to_string() == "minecraft:login" {
                lock(&self.shared.others).clear();
            }
            return;
        };
        if payload.channel.to_string() != CHANNEL {
            return;
        }
        let Some(players) = parse::players(&payload.data) else {
            return;
        };
        // This player's own is read from its equipment, which obeys its own setting.
        let own = host.local_player().map(|p| p.entity().id());
        *lock(&self.shared.others) =
            players.into_iter().filter(|(id, _)| Some(*id) != own).collect();
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _: &mut ClientTickPostEvent) {
        let worn = (|| {
            let player = host.local_player()?;
            if host.setting_bool(CHESTPLATE) == Some(false) {
                return None;
            }
            let stack = host.living(player.entity())?.equipment(host, EquipmentSlot::Chest)?;
            if stack.item().id(host) != ELYTRA {
                return None;
            }
            let chest = hidden_chest(&stack)?;
            Some((player.entity().id(), chest))
        })();
        let show_others = host.setting_bool(OTHERS) != Some(false);
        self.shared.show_others.store(show_others, Ordering::Relaxed);
        if worn.is_some() || (show_others && !lock(&self.shared.others).is_empty()) {
            for (model, layer) in [
                (&self.shared.wide, "minecraft:player#chestplate"),
                (&self.shared.slim, "minecraft:player_slim#chestplate"),
            ] {
                let mut model = lock(model);
                if model.is_none() {
                    *model = host.bake_layer(layer);
                    // Slow, and a call that takes 100 ms stops the mod: one a tick.
                    if model.is_some() {
                        break;
                    }
                }
            }
        }
        *lock(&self.shared.worn) = worn;
    }
}
