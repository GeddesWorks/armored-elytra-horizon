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
/// Stands in for the player when only the chestplate is drawn on a screen (see `Preview`).
const STAND_IN: &str = "minecraft:endermite";
/// The stand-in's height, and how high above the feet a player's chestplate starts, in blocks.
const STAND_IN_HEIGHT: f32 = 0.3;
const CHEST_BOTTOM: f32 = 0.5;
/// How far up and left of the screen the player is drawn for its pose, in GUI pixels.
const OFF_SCREEN: f32 = 4000.0;
/// The slots of the creative screen's inventory tab, the one that shows the player.
const CREATIVE_INVENTORY_SLOTS: usize = 41;

/// What the player wears on its head.
#[derive(Clone, Default)]
enum Head {
    #[default]
    Bare,
    Helmet(Chest),
    /// A skull, a pumpkin...: something this mod can't draw.
    Other,
}

/// The player as a screen shows it.
struct Posed {
    parts: PosedParts,
    slim: bool,
}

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
    /// The player's own model and the helmet's, for the head a screen shows.
    player: Mutex<Option<ModelPart>>,
    helmet: Mutex<Option<ModelPart>>,
    head: Mutex<Head>,
    /// The player's skin.
    skin: Mutex<Option<String>>,
    /// Set while the player is drawn off screen, to keep the pose of its parts in `posed`.
    posing: AtomicBool,
    /// Set only while the stand-in is drawn.
    posed: Mutex<Option<Posed>>,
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

fn head(stack: Option<&ItemStack>, host: &dyn ClientHost) -> Head {
    let Some(stack) = stack.filter(|s| s.item().id(host) != "minecraft:air") else {
        return Head::Bare;
    };
    let mut text = format!("{} ", stack.item().id(host));
    if let Some(components) = stack.components() {
        flatten(&Tag::Compound(components.as_nbt().clone()), &mut text, 0);
    }
    if text.contains("minecraft:equippable") {
        return Head::Other;
    }
    parse::piece(&text, "_helmet").map_or(Head::Other, Head::Helmet)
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
        if self.shared.posing.load(Ordering::Relaxed) {
            *lock(&self.shared.posed) = parts.map(|p| Posed { parts: *p, slim: self.slim });
            return Ok(());
        }
        let Some(parts) = parts else {
            return Ok(());
        };
        if let Some((_, chest)) = lock(&self.shared.worn).as_ref().filter(|w| w.0 == entity.id) {
            return self.shared.draw_chest(chest, parts, self.slim, false, draw);
        }
        if !self.shared.show_others.load(Ordering::Relaxed) {
            return Ok(());
        }
        match lock(&self.shared.others).get(&entity.id) {
            Some(chest) => self.shared.draw_chest(chest, parts, self.slim, false, draw),
            None => Ok(()),
        }
    }
}

/// Draws the chestplate, and the head that can hang in front of it, for a screen: on the stand-in.
struct Preview(Arc<Shared>);

impl EntityRenderLayer for Preview {
    fn submit(
        &self,
        _: &EntityRenderState,
        _: Option<&PosedParts>,
        draw: &mut dyn BlockEntityDrawContext,
    ) -> Result<(), String> {
        let posed = lock(&self.0.posed);
        let Some(Posed { parts, slim }) = posed.as_ref() else {
            return Ok(());
        };
        // The head too, or a chestplate drawn over the player covers a face that looks down.
        self.0.draw_head(parts, draw)?;
        match lock(&self.0.worn).as_ref() {
            Some((_, chest)) => self.0.draw_chest(chest, parts, *slim, true, draw),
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
        stand_in: bool,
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
        if stand_in {
            stand_in_frame(draw);
        } else {
            draw.model_frame();
        }
        let drawn = draw_armor(model, chest, draw);
        draw.pop();
        drawn
    }

    /// The player's head and helmet, on the stand-in.
    fn draw_head(
        &self,
        parts: &PosedParts,
        draw: &mut dyn BlockEntityDrawContext,
    ) -> Result<(), String> {
        let head = lock(&self.head);
        let skin = lock(&self.skin);
        let (mut player, mut helmet) = (lock(&self.player), lock(&self.helmet));
        let (Some(skin), Some(player), Some(helmet), Some(posed)) =
            (skin.as_ref(), player.as_mut(), helmet.as_mut(), parts.get(HumanoidPart::Head))
        else {
            return Ok(());
        };
        if matches!(*head, Head::Other) {
            return Ok(());
        }
        draw.push();
        stand_in_frame(draw);
        let mut drawn = Ok(());
        if let Some(part) = player.get_child_mut("head") {
            part.load_pose(posed.pose);
            if !draw.model_part(part, skin, 0xFF_FFFF) {
                drawn = Err(format!("missing the skin {skin}"));
            }
        }
        if let (Head::Helmet(worn), Some(part)) = (&*head, helmet.get_child_mut("head")) {
            part.load_pose(posed.pose);
            drawn = drawn.and(draw_armor(part, worn, draw));
        }
        draw.pop();
        drawn
    }
}

/// The frame of a player's model on the stand-in, whose own lacks the player renderer's 15/16
/// scale.
fn stand_in_frame(draw: &mut dyn BlockEntityDrawContext) {
    draw.model_frame();
    draw.translate([0.0, 1.501, 0.0]);
    draw.scale([0.9375; 3]);
    draw.translate([0.0, -1.501, 0.0]);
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

/// Where a screen shows the player: its box, and GUI pixels a block. The numbers are the game's
/// own (`InventoryScreen`, `CreativeModeInventoryScreen`).
fn preview_box(screen: &ScreenView<'_>) -> Option<([f32; 4], f32)> {
    if screen.menu.is_some() || screen.title.is_some() {
        return None;
    }
    let ([x0, y0, x1, y1], size) = match (screen.id, screen.slots) {
        ("inventory", _) => ([26.0, 8.0, 75.0, 78.0], 30.0),
        ("creative", CREATIVE_INVENTORY_SLOTS) => ([73.0, 6.0, 105.0, 49.0], 20.0),
        _ => return None,
    };
    let [x, y, ..] = screen.rect;
    Some(([x + x0, y + y0, x + x1, y + y1], size))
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
        for model in
            [&self.shared.wide, &self.shared.slim, &self.shared.player, &self.shared.helmet]
        {
            *lock(model) = None;
        }
        for (target, slim) in [(PlayerModel::Wide, false), (PlayerModel::Slim, true)] {
            let layer = Arc::new(Layer { shared: self.shared.clone(), slim });
            let _ = event.layers.add(LayerTarget::Player(target), layer);
        }
        let preview = Arc::new(Preview(self.shared.clone()));
        let _ = event.layers.add(LayerTarget::Entity(STAND_IN.into()), preview);
    }

    /// The game leaves mods' layers off the player it shows in the inventory, so the chestplate is
    /// drawn over it. A layer draws only on an entity: the player is drawn off screen for the pose
    /// of its parts, then the chestplate on a small stand-in whose own body is clipped away.
    fn screen_render_foreground(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenRenderForegroundEvent<'_>,
    ) {
        if lock(&self.shared.worn).is_none() {
            return;
        }
        let (Some((rect, size)), Some(player)) = (preview_box(event.screen), host.local_player())
        else {
            return;
        };
        *lock(&self.shared.skin) = host.local_player_arm_skin().map(|(skin, _)| skin.to_owned());
        // Box and mouse move together, so the head turns as it does in the real box.
        let [mouse_x, mouse_y] = event.screen.mouse;
        let away = rect.map(|at| at - OFF_SCREEN);
        let look = GuiEntityLook::At([mouse_x - OFF_SCREEN, mouse_y - OFF_SCREEN]);
        self.shared.posing.store(true, Ordering::Relaxed);
        let drawn = event.draw.entity(
            &GuiEntity::existing(player.entity()),
            GuiEntityView::new(away, size, 0.0, look),
        );
        self.shared.posing.store(false, Ordering::Relaxed);
        if drawn.is_ok() {
            let [x0, y0, x1, y1] = rect;
            // The player stands with its middle 1/16 of a block above the box's.
            let middle = 0.9 + 0.0625;
            let bottom = (y0 + y1) / 2.0 + (middle - CHEST_BOTTOM) * size;
            if event.draw.push_clip([x0, y0, x1 - x0, bottom - y0]).is_ok() {
                let look = GuiEntityLook::At(event.screen.mouse);
                let view = GuiEntityView::new(rect, size, middle - STAND_IN_HEIGHT / 2.0, look);
                let _ = event.draw.entity(&GuiEntity::kind(STAND_IN), view);
                let _ = event.draw.pop_clip();
            }
        }
        *lock(&self.shared.posed) = None;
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
            let helmet = host.living(player.entity())?.equipment(host, EquipmentSlot::Head);
            *lock(&self.shared.head) = head(helmet.as_ref(), host);
            Some((player.entity().id(), chest))
        })();
        let show_others = host.setting_bool(OTHERS) != Some(false);
        self.shared.show_others.store(show_others, Ordering::Relaxed);
        if worn.is_some() || (show_others && !lock(&self.shared.others).is_empty()) {
            // Slim and wide players have the same head.
            for (model, layer) in [
                (&self.shared.wide, "minecraft:player#chestplate"),
                (&self.shared.slim, "minecraft:player_slim#chestplate"),
                (&self.shared.player, "minecraft:player#main"),
                (&self.shared.helmet, "minecraft:player#helmet"),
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
