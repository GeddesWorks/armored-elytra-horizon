package dev.geddes.armoredelytrasync;

import java.io.ByteArrayOutputStream;
import java.io.DataOutputStream;
import java.io.IOException;
import java.lang.reflect.Method;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.Set;
import org.bukkit.Material;
import org.bukkit.NamespacedKey;
import org.bukkit.entity.Player;
import org.bukkit.event.EventHandler;
import org.bukkit.event.Listener;
import org.bukkit.event.player.PlayerJoinEvent;
import org.bukkit.inventory.ItemStack;
import org.bukkit.persistence.PersistentDataType;
import org.bukkit.plugin.java.JavaPlugin;

/**
 * Sends every player the hidden chestplates of all worn PaperTweaks armored elytras. The bytes are
 * passed on as they are; the client mod reads them. The message is described in the mod's parse.rs.
 */
public final class ArmoredElytraSync extends JavaPlugin implements Listener {
    private static final String CHANNEL = "armored_elytra:players";
    private static final NamespacedKey CHESTPLATE = new NamespacedKey("vanillatweaks", "ae.chestplate_item");
    /** Longer than any real chestplate; keeps the whole list far below the 1 MiB packet limit. */
    private static final int MAX_ITEM = 8192;
    private static final int MAX_PLAYERS = 100;

    private byte[] last;

    @Override
    public void onEnable() {
        this.last = this.snapshot();
        this.getServer().getMessenger().registerOutgoingPluginChannel(this, CHANNEL);
        this.getServer().getPluginManager().registerEvents(this, this);
        this.getServer().getScheduler().runTaskTimer(this, this::update, 1, 5);
        this.getServer().getOnlinePlayers().forEach(this::send);
    }

    @EventHandler
    public void onJoin(final PlayerJoinEvent event) {
        this.send(event.getPlayer());
    }

    private void update() {
        final byte[] now = this.snapshot();
        if (!Arrays.equals(now, this.last)) {
            this.last = now;
            this.getServer().getOnlinePlayers().forEach(this::send);
        }
    }

    private byte[] snapshot() {
        record Worn(int id, byte[] chestplate) {}
        final List<Worn> worn = new ArrayList<>();
        for (final Player player : this.getServer().getOnlinePlayers()) {
            final ItemStack chest = player.getInventory().getChestplate();
            if (chest == null || chest.getType() != Material.ELYTRA || worn.size() == MAX_PLAYERS) {
                continue;
            }
            final byte[] item = chest.getPersistentDataContainer().get(CHESTPLATE, PersistentDataType.BYTE_ARRAY);
            if (item != null && item.length <= MAX_ITEM) {
                worn.add(new Worn(player.getEntityId(), item));
            }
        }
        final ByteArrayOutputStream bytes = new ByteArrayOutputStream();
        try (DataOutputStream out = new DataOutputStream(bytes)) {
            out.writeByte(1);
            out.writeShort(worn.size());
            for (final Worn w : worn) {
                out.writeInt(w.id());
                out.writeInt(w.chestplate().length);
                out.write(w.chestplate());
            }
        } catch (final IOException e) {
            throw new IllegalStateException(e);
        }
        return bytes.toByteArray();
    }

    private void send(final Player player) {
        try {
            announce(player);
            player.sendPluginMessage(this, CHANNEL, this.last);
        } catch (final RuntimeException e) {
            this.getLogger().warning("Could not send to " + player.getName() + ": " + e);
        }
    }

    /**
     * Bukkit drops a message on a channel the client didn't announce, and a Horizon mod has no way to
     * announce one. Clients without the mod ignore it, as the protocol asks. Soulshale's Open Bukkit
     * Layer has no such method, and needs none: it sends on any channel.
     */
    @SuppressWarnings("unchecked")
    private static void announce(final Player player) {
        if (!player.getListeningPluginChannels().contains(CHANNEL)) {
            try {
                final Method channels = player.getClass().getMethod("channels");
                ((Set<String>) channels.invoke(player)).add(CHANNEL);
            } catch (final ReflectiveOperationException e) {
                // Not CraftBukkit: just send.
            }
        }
    }
}
