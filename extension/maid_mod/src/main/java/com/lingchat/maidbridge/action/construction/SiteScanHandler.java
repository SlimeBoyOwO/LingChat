package com.lingchat.maidbridge.action.construction;

import com.github.tartaricacid.touhoulittlemaid.entity.passive.EntityMaid;
import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.lingchat.maidbridge.action.mine.MineRules;
import com.lingchat.maidbridge.bridge.Envelope;
import com.lingchat.maidbridge.bridge.MessageHandler;
import com.lingchat.maidbridge.bridge.Protocol;
import com.lingchat.maidbridge.maid.MaidQueries;
import java.util.HashMap;
import java.util.Map;
import net.minecraft.commands.arguments.blocks.BlockStateParser;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Direction;
import net.minecraft.server.MinecraftServer;
import net.minecraft.server.level.ServerPlayer;
import net.minecraft.tags.BlockTags;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.phys.BlockHitResult;

/**
 * {@code maid_site_scan}：给建筑选址用的一块地形。
 *
 * <p>以锚点为基准取一个长方体（{@code from} / {@code to} 是相对锚点的两个角），回两样东西：
 * 每一列的地面高度与地表方块，给导演看地势；露在外面的方块清单（带方块状态），给预览拼地形。
 * 地面高度相对扫描盒底面，-1 表示盒内没有地面，-2 表示那一列的区块没加载。
 * 锚点可以是主人准星指着的那一格，也可以是插件给的坐标（导演完成后按原锚点再扫一次）。
 * 只读世界，不改任何东西。
 */
public class SiteScanHandler implements MessageHandler {
    private static final int MAX_SPAN_XZ = 64;
    private static final int MAX_SPAN_Y = 64;
    /** 露在外面的方块最多回这么多，超出就截断并标记。 */
    private static final int MAX_BLOCKS = 40000;

    private final MinecraftServer server;

    public SiteScanHandler(MinecraftServer server) {
        this.server = server;
    }

    @Override
    public JsonObject handle(JsonObject request) {
        if (server == null) {
            return rejected("not_ready", MaidQueries.NOT_READY);
        }
        JsonObject data = Envelope.data(request);
        EntityMaid maid = MaidQueries.findMaidById(server, Envelope.string(data, "maid_id"));
        if (maid == null) {
            return rejected("maid_not_found", MaidQueries.NOT_FOUND);
        }
        Level level = maid.level();

        BlockPos anchor;
        JsonObject anchorObject = data.has("anchor") && data.get("anchor").isJsonObject()
                ? data.getAsJsonObject("anchor") : null;
        if (anchorObject == null || anchorObject.has("looked")) {
            ServerPlayer owner = MaidQueries.owner(maid);
            if (owner == null || owner.level() != level) {
                return rejected("player_away", "玩家不在她这里，不知道要看哪片地");
            }
            BlockHitResult gaze = MaidQueries.gazeHit(owner, MineRules.ANCHOR_RAY);
            if (gaze == null) {
                return rejected("no_target", "先看向要盖房子的那片地面");
            }
            anchor = gaze.getBlockPos();
        } else {
            Integer x = intOf(anchorObject, "x");
            Integer y = intOf(anchorObject, "y");
            Integer z = intOf(anchorObject, "z");
            if (x == null || y == null || z == null) {
                return rejected("bad_anchor", "锚点缺少坐标");
            }
            anchor = new BlockPos(x, y, z);
        }

        int[] from = triple(data, "from");
        int[] to = triple(data, "to");
        if (from == null || to == null) {
            return rejected("bad_box", "扫描范围要给 from 与 to 两个角");
        }
        int minX = anchor.getX() + Math.min(from[0], to[0]);
        int minY = anchor.getY() + Math.min(from[1], to[1]);
        int minZ = anchor.getZ() + Math.min(from[2], to[2]);
        int sizeX = Math.abs(to[0] - from[0]) + 1;
        int sizeY = Math.abs(to[1] - from[1]) + 1;
        int sizeZ = Math.abs(to[2] - from[2]) + 1;
        if (sizeX > MAX_SPAN_XZ || sizeZ > MAX_SPAN_XZ || sizeY > MAX_SPAN_Y) {
            return rejected("box_too_large", "扫描范围太大");
        }
        minY = Math.max(minY, level.getMinBuildHeight());
        int maxY = Math.min(minY + sizeY - 1, level.getMaxBuildHeight() - 1);
        sizeY = maxY - minY + 1;
        if (sizeY <= 0) {
            return rejected("bad_box", "扫描范围不在世界高度内");
        }

        Map<String, Integer> paletteIndex = new HashMap<>();
        JsonArray palette = new JsonArray();
        JsonArray blocks = new JsonArray();
        JsonArray ground = new JsonArray();
        JsonArray surface = new JsonArray();
        JsonArray cover = new JsonArray();
        int count = 0;
        int unloaded = 0;
        boolean truncated = false;
        BlockPos.MutableBlockPos pos = new BlockPos.MutableBlockPos();
        BlockPos.MutableBlockPos near = new BlockPos.MutableBlockPos();

        for (int dz = 0; dz < sizeZ; dz++) {
            for (int dx = 0; dx < sizeX; dx++) {
                int wx = minX + dx;
                int wz = minZ + dz;
                if (!level.isLoaded(pos.set(wx, minY, wz))) {
                    ground.add(-2);
                    surface.add(-1);
                    cover.add(0);
                    unloaded++;
                    continue;
                }
                int groundY = -1;
                int groundState = -1;
                int above = 0;
                for (int dy = sizeY - 1; dy >= 0; dy--) {
                    BlockState state = level.getBlockState(pos.set(wx, minY + dy, wz));
                    if (state.isAir()) {
                        continue;
                    }
                    boolean exposed = dx == 0 || dz == 0 || dx == sizeX - 1 || dz == sizeZ - 1
                            || dy == sizeY - 1 || exposed(level, pos, near);
                    int index = -1;
                    if (exposed || groundY < 0) {
                        index = indexOf(state, paletteIndex, palette);
                    }
                    if (groundY < 0) {
                        if (isGround(state)) {
                            groundY = dy;
                            groundState = index;
                        } else if (!state.canBeReplaced()) {
                            above++;
                        }
                    }
                    if (exposed) {
                        if (count >= MAX_BLOCKS) {
                            truncated = true;
                        } else {
                            blocks.add(dx);
                            blocks.add(dy);
                            blocks.add(dz);
                            blocks.add(index);
                            count++;
                        }
                    }
                }
                ground.add(groundY);
                surface.add(groundState);
                cover.add(above);
            }
        }

        JsonObject result = new JsonObject();
        result.addProperty("ok", true);
        result.addProperty("dimension", level.dimension().location().toString());
        result.add("anchor", posJson(anchor));
        result.add("origin", posJson(new BlockPos(minX, minY, minZ)));
        JsonArray size = new JsonArray();
        size.add(sizeX);
        size.add(sizeY);
        size.add(sizeZ);
        result.add("size", size);
        result.add("palette", palette);
        result.add("blocks", blocks);
        result.add("ground", ground);
        result.add("surface", surface);
        result.add("cover", cover);
        result.addProperty("truncated", truncated);
        result.addProperty("unloaded_columns", unloaded);
        return Envelope.response(Protocol.MAID_SITE_SCAN_RESULT, result);
    }

    /** 地面：实心或液面；树叶、原木与花草这类不算，它们算地面上的遮挡。 */
    private static boolean isGround(BlockState state) {
        if (!state.getFluidState().isEmpty()) {
            return true;
        }
        if (state.is(BlockTags.LEAVES) || state.is(BlockTags.LOGS) || state.canBeReplaced()) {
            return false;
        }
        return state.blocksMotion();
    }

    /** 六个邻格里有一格不是不透明的完整方块，这一格就露在外面。 */
    private static boolean exposed(Level level, BlockPos pos, BlockPos.MutableBlockPos near) {
        for (Direction direction : Direction.values()) {
            near.setWithOffset(pos, direction);
            if (!level.getBlockState(near).isSolidRender(level, near)) {
                return true;
            }
        }
        return false;
    }

    private static int indexOf(BlockState state, Map<String, Integer> paletteIndex, JsonArray palette) {
        String key = BlockStateParser.serialize(state);
        Integer index = paletteIndex.get(key);
        if (index == null) {
            index = palette.size();
            paletteIndex.put(key, index);
            palette.add(key);
        }
        return index;
    }

    private static JsonObject posJson(BlockPos pos) {
        JsonObject out = new JsonObject();
        out.addProperty("x", pos.getX());
        out.addProperty("y", pos.getY());
        out.addProperty("z", pos.getZ());
        return out;
    }

    private static int[] triple(JsonObject data, String key) {
        JsonElement element = data.get(key);
        if (element == null || !element.isJsonArray() || element.getAsJsonArray().size() != 3) {
            return null;
        }
        int[] out = new int[3];
        for (int i = 0; i < 3; i++) {
            JsonElement value = element.getAsJsonArray().get(i);
            if (!value.isJsonPrimitive() || !value.getAsJsonPrimitive().isNumber()) {
                return null;
            }
            out[i] = value.getAsInt();
        }
        return out;
    }

    private static Integer intOf(JsonObject object, String key) {
        JsonElement value = object.get(key);
        if (value == null || !value.isJsonPrimitive() || !value.getAsJsonPrimitive().isNumber()) {
            return null;
        }
        return value.getAsInt();
    }

    private static JsonObject rejected(String code, String reason) {
        JsonObject result = new JsonObject();
        result.addProperty("ok", false);
        result.addProperty("reason_code", code);
        result.addProperty("reason", reason);
        return Envelope.response(Protocol.MAID_SITE_SCAN_RESULT, result);
    }
}
