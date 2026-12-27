# Armored Elytra for Horizon

Shows the chestplate hidden inside an armored elytra together with the wings, in [Horizon](https://github.com/horizon-rust/horizon), the Rust Minecraft client.

![Another player's armored elytra, drawn with its chestplate and trim](docs/other-player.png)

This is a port of the Java mod [Armored Elytra](https://github.com/mrmelon54/armored_elytra) ([Modrinth](https://modrinth.com/mod/armored-elytra)) by **MrMelon54**. The idea and the design are theirs. The code here was written anew in Rust after reading the original's source, and contains none of its textures or icons. MrMelon54 doesn't make or endorse this port, so please report problems [here](https://github.com/GeddesWorks/armored-elytra-horizon/issues), not to them.

## What it does

- Draws the hidden chestplate on you: material, leather dye, armor trim and enchantment glint.
- Draws it on your character in the inventory too.
- Puts a small chestplate on the item's icon.
- Draws other players' hidden chestplates, if the server runs the plugin below.

Each has its own switch in Options > Mods.

It reads armored elytras made by the PaperTweaks plugin (`vanillatweaks:ae.chestplate_item`). Those are the only ones it has been tested with. The original supports more datapacks and plugins than this port does.

## Install

Client: put `armored_elytra-<version>.hmod` from the [releases](https://github.com/GeddesWorks/armored-elytra-horizon/releases) in `horizon-mods/`, and turn it on in Options > Mods.

### Server plugin, for other players' chestplates

A Horizon mod can read only its own player's equipment. `ArmoredElytraSync` is a small Paper plugin that tells players with this mod which chestplates the others are wearing. Put its jar in the server's `plugins/` folder and restart. Players without the mod notice nothing.

Tested on Paper 26.3, and on Soulshale (26.4.1) with its Open Bukkit Layer.

It sends, on the plugin channel `armored_elytra:players`, the entity id and the hidden chestplate item of every player wearing an armored elytra, to every player on the server.

## Build

Mod, with [`cargo-horizon-mod`](https://github.com/horizon-rust/horizon):

```sh
cargo horizon-mod build --wasm
```

Plugin, with a JDK 21 or newer:

```sh
PAPER_LIBS=/path/to/paper/libraries server-plugin/build.sh
```

## License

[GPL-3.0-only](LICENSE), for the mod and the plugin.

- Original mod: Copyright (C) MrMelon54, [mrmelon54/armored_elytra](https://github.com/mrmelon54/armored_elytra), LGPL-3.0 (its mod metadata says GPL-3.0-only)
- This port: Copyright (C) 2026 GeddesWorks

It contains no Minecraft files. Armor and trims are drawn from the player's own copy of the game.

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.
