"""导演蓝图：选址扫描 → 导演按 minecraft-builder-skill 写 recipe → 插件跑脚本出 NBT → 拼地形预览。

链路分两段，中间隔着一次导演任务：

- 发起（`maid_plan_building`）：模组按主人准星扫一块地形，插件把地面高度、地表方块与
  遮挡翻成网格交给导演，并把锚点、愿望、规模放进任务 context，宿主完成时原样带回。
- 完成（`director_task` 信号 → `on_task_done`）：取走 recipe，按原锚点再扫一次地形，
  在沙箱里跑 skill 的 `run-build.mjs` 得到 NBT，再用 `scripts/site-preview.mjs` 拆成施工
  格子并与地形拼成预览，最后用 skill 的预览服务开应用内窗口。构建或校验失败重试一次。

适配脚本把施工格子（相对锚点）随标准输出交回来，这里用 `tools.building.send_build` 发给
模组 `maid_build`，图纸坐标对准当初选址的那一格地面。
"""

import json

from plugin_host import (
    add_prompt_line,
    director_task_start,
    director_task_status,
    director_task_take,
    open_plugin_view,
    script_run,
    script_serve,
    script_stop,
)

from bridge import ask, ready
from naming import names, narrate
from tools.building import blueprint, send_build
from wording import as_int, item_name

KIND = "building"
SKILL = "minecraft-builder-skill"
SUBMIT_TOOL = "submit_building_recipe"
RUN_BUILD = f"skills/{SKILL}/scripts/run-build.mjs"
PREVIEW = f"skills/{SKILL}/scripts/preview.mjs"
ADAPTER = "scripts/site-preview.mjs"

# 等级 → 建筑本身的最大边长（方块）。规模约束只在插件侧校验，宿主不解释建筑语义。
LEVEL_LIMITS = {"small": 9, "medium": 17, "large": 33, "custom": 33}
DEFAULT_LEVEL = "medium"
MAX_CELLS = 2048
MAX_ATTEMPTS = 2
# 这些拒绝原因下图纸会留在模组里，处理好之后可以接着盖，不必重新构思。
KEEP_BLUEPRINT = ("抱着", "昏迷", "活动范围", "加载")

# 建造区在建筑高度之外往下多留几层：y=BASE-1 是主人指着的那一格地面，再往下给地基。
BASE = 4
# 预览时建造区四周多扫的地形，以及建造区上下多扫的层数。
MARGIN = 6
BELOW = 3
ABOVE = 2

SCAN_TIMEOUT_MS = 5000
BUILD_TIMEOUT_MS = 60000
PROMPT_CHAR_LIMIT = 2000
RECIPE_ECHO_LIMIT = 12000

SUBMIT_SPEC = {
    "tool": SUBMIT_TOOL,
    "description": "提交建筑 recipe。整个任务只调用一次；提交后插件会运行它并打开预览。",
    "parameters": {
        "type": "object",
        "properties": {
            "summary": {
                "type": "string",
                "description": "一句中文：建的是什么、多大、主要材料（不超过 120 字）",
            },
            "recipe": {
                "type": "string",
                "description": "完整的 ESM recipe 源码：export default function build(api) {...}",
            },
        },
        "required": ["summary", "recipe"],
    },
    "result_field": "recipe",
    "summary_field": "summary",
}

GROUND_HINT = (
    "每一格是这一列地面最高那一格的 y（建造区坐标）；'-' 表示比 y=0 还低，'^' 表示高过建造区顶，"
    "'?' 表示那里的区块没加载。行是 z（北→南），列是 x（西→东）。"
)


def plan_building(ctx):
    """把玩家想建的东西交给导演；立刻返回，不等蓝图。"""
    maid, error = ready(ctx)
    if not maid:
        return {"ok": False, "error": error}

    args = ctx.get("args") or {}
    wish = args.get("prompt")
    wish = wish.strip()[:PROMPT_CHAR_LIMIT] if isinstance(wish, str) else ""
    if not wish:
        return {"ok": False, "error": "要说清楚想建什么"}

    scale, error = _parse_scale(args)
    if error:
        return {"ok": False, "error": error}

    # 已经在构思或正在盖的时候不再接新的：重复投递只会把上一座顶掉
    maid_name, player_name = names()
    status = director_task_status()
    task = status.get("task") if status.get("ok") else None
    if (
        isinstance(task, dict)
        and (task.get("kind") or "").strip() == KIND
        and (task.get("status") or "").strip() == "running"
    ):
        return {"ok": True, "message": f"{maid_name}已经在构思了，等这一轮想完再说。"}
    state, building = blueprint()
    if state == "running":
        return {
            "ok": True,
            "message": f"已经有蓝图了，{maid_name}正照着蓝图盖{building}，不用再构思，等这座盖完再说。",
        }
    if state == "pending":
        return {
            "ok": True,
            "message": f"已经有{building}的蓝图了，只是还没开工；处理好之后叫她接着盖就行，不用再构思。",
        }

    zone = [scale["width"], scale["height"] + BASE, scale["depth"]]
    site, error = _scan(maid, {"looked": True}, zone)
    if error:
        return {"ok": False, "error": error}

    plan = {
        "attempt": 1,
        "wish": wish,
        "scale": scale,
        "zone": zone,
        "anchor": site.get("anchor"),
        "dimension": site.get("dimension") or "",
    }
    error = _start(plan, site)
    if error:
        return {"ok": False, "error": error}

    return {
        "ok": True,
        "message": (
            f"{maid_name}把{player_name}想要的建筑和那片地记在心里，正仔细构思怎么盖。"
            "想好会照着构思开工，也会弹出预览给你看。"
        ),
    }


def on_task_done(ctx, payload):
    """导演任务结束：取 recipe、跑构建、拼预览、交给模组施工，并写一条旁白。返回旁白文本。"""
    maid_name, player = names()
    status = (payload.get("status") or "").strip()
    if status == "failed":
        error = (payload.get("error") or "").strip()
        return f"［建筑］工具执行失败：{error or '建筑构思没有完成，也没有给出原因'}。"
    if status != "done":
        return ""

    taken = director_task_take(task_id=(payload.get("taskId") or "").strip())
    if not taken.get("ok"):
        return f"［建筑］工具执行失败：取不到建筑图纸（{taken.get('error') or '原因不明'}）。"
    plan = taken.get("context")
    recipe = taken.get("result")
    summary = (taken.get("summary") or "").strip()
    if not isinstance(plan, dict) or not isinstance(plan.get("anchor"), dict):
        return "［建筑］工具执行失败：图纸里找不到当初选好的那片地。"
    if not isinstance(recipe, str) or not recipe.strip():
        return _retry_or_fail(ctx, plan, "", "提交的 recipe 是空的", None)

    maid, error = ready(ctx)
    if not maid:
        return f"［建筑］工具执行失败：{error}。"
    site, error = _scan(maid, plan["anchor"], plan["zone"])
    if error:
        return f"［建筑］工具执行失败：{error}。"

    built = script_run(
        RUN_BUILD,
        args=["recipe.mjs", "--out-dir", "out", "--name", "build", "--json"],
        files={"recipe.mjs": recipe},
        timeout_ms=BUILD_TIMEOUT_MS,
    )
    if not built.get("ok"):
        return _retry_or_fail(ctx, plan, recipe, _script_error(built, "recipe 运行失败"), site)
    nbt = (built.get("files") or {}).get("out/build.nbt")
    if not nbt:
        return _retry_or_fail(ctx, plan, recipe, "recipe 运行完没有产出结构文件", site)

    adapted = script_run(
        ADAPTER,
        files={
            "build.nbt": nbt,
            "site.json": json.dumps(site, separators=(",", ":")),
            "plan.json": json.dumps(_placement(plan, site), separators=(",", ":")),
        },
        timeout_ms=BUILD_TIMEOUT_MS,
    )
    if not adapted.get("ok"):
        return _retry_or_fail(ctx, plan, recipe, _script_error(adapted, "蓝图校验失败"), site)
    stats = _last_json(adapted.get("stdout"))
    print(f"[mc_maid_bridge] 建筑蓝图已生成：{stats.get('cells')} 格，施工清单在 {adapted.get('workdir')}/out/cells.json")

    text = f"［建筑］{maid_name}先把要盖的建筑在脑子里仔细过了一遍：{summary or '一座建筑'}"
    text += f"（{as_int(stats.get('cells'), 0)} 块，{_materials_text(stats.get('materials'))}）。"
    # 先发施工再开预览：预览窗口会抢焦点，单机游戏失焦就可能暂停，而暂停时模组
    # 不处理任何请求；先开窗口再发建造帧，等于把开工拖到超时。
    cells = stats.get("build")
    if not isinstance(cells, list) or not cells:
        return text + f"施工清单是空的，{maid_name}没有开工。"
    frame, error = send_build(
        maid, _short_name(summary), site.get("anchor") or plan["anchor"], cells
    )
    if error:
        text += f"{maid_name}没能开工：{error}。"
        if any(word in error for word in KEEP_BLUEPRINT):
            text += "图纸先留在她那儿，处理好之后叫她接着盖就能开工。"
    elif frame.get("resumed"):
        text += f"{maid_name}回到之前没盖完的工地接着盖了。"
    else:
        text += f"{maid_name}照着构思开工了，盖好了或者卡住会开口。"

    preview = (adapted.get("files") or {}).get("out/preview.nbt")
    error = _open_preview(preview, summary)
    if error:
        text += f"预览没能打开：{error}。"
    else:
        text += f"{player}面前弹出了预览窗口，建筑放在那片地的实际地形上。"
    return text


def _start(plan, site, problem="", recipe=""):
    """投递一次导演任务。返回错误说明，成功时为空串。"""
    result = director_task_start(
        KIND,
        {
            "system_prompt": _system_prompt(plan),
            "prompt": _request_prompt(plan, site, problem, recipe),
            "include_recent": True,
            "tier": "advanced",
            "skills": [SKILL],
            "submit": SUBMIT_SPEC,
            "context": plan,
        },
    )
    if not result.get("ok"):
        return result.get("error") or "建筑构思没能开始"
    return ""


def _retry_or_fail(ctx, plan, recipe, problem, site):
    """构建或校验失败：还有次数就把报错交回导演重写，否则如实报失败。"""
    attempt = as_int(plan.get("attempt"), 1)
    print(f"[mc_maid_bridge] 建筑 recipe 第 {attempt} 次没通过：{problem[:300]}")
    if attempt >= MAX_ATTEMPTS:
        return f"［建筑］工具执行失败：这样构思了两次还是没能得到能用的图纸（{problem[:200]}）。"
    if site is None:
        maid, error = ready(ctx)
        if not maid:
            return f"［建筑］工具执行失败：{error}。"
        site, error = _scan(maid, plan["anchor"], plan["zone"])
        if error:
            return f"［建筑］工具执行失败：{error}。"
    retry = dict(plan)
    retry["attempt"] = attempt + 1
    error = _start(retry, site, problem, recipe)
    if error:
        return f"［建筑］工具执行失败：重新构思时没能开始（{error}）。"
    return ""


def _open_preview(preview, summary):
    """起 skill 的预览服务并放进应用内窗口。返回错误说明，成功时为空串。"""
    if not preview:
        return "没有生成预览文件"
    served = script_serve(PREVIEW, args=["--nbt", "preview.nbt", "--no-open"], files={"preview.nbt": preview})
    if not served.get("ok"):
        return served.get("error") or "预览服务没能启动"
    title = "建筑预览"
    if summary:
        title += f" · {summary[:24]}"
    opened = open_plugin_view(
        served.get("url") or "",
        run_id=served.get("run_id"),
        title=title,
        width=1100,
        height=760,
    )
    if not opened.get("ok"):
        script_stop(served.get("run_id"))
        return opened.get("error") or "预览窗口没能打开"
    return ""


def _scan(maid, anchor, zone):
    """让模组扫建造区与四周一圈地形。返回 (扫描结果, 错误说明)。"""
    left, _, front = _shift(zone)
    response, error = ask(
        {
            "type": "maid_site_scan",
            "data": {
                "maid_id": maid,
                "anchor": anchor,
                "from": [left - MARGIN, 1 - BASE - BELOW, front - MARGIN],
                "to": [left + zone[0] - 1 + MARGIN, zone[1] - BASE + ABOVE, front + zone[2] - 1 + MARGIN],
            },
        },
        SCAN_TIMEOUT_MS,
    )
    if error:
        return None, error
    data = response.get("data") or {}
    if response.get("type") == "error":
        message = narrate(data.get("message")) or ""
        if "不支持" in message:
            return None, "游戏里装的模组版本还不会看地形，先更新模组"
        return None, message or "游戏那边没能扫描地形"
    if not data.get("ok"):
        return None, narrate(data.get("reason")) or "游戏那边没能扫描地形"
    return data, ""


def _shift(zone):
    """建造区坐标 → 相对锚点的偏移：水平居中，y=BASE 是地面以上第一格。"""
    return [-(zone[0] // 2), 1 - BASE, -(zone[2] // 2)]


def _placement(plan, site):
    """适配脚本要的对位：建造区原点在扫描盒里的位置，以及换算到锚点坐标的偏移。"""
    zone = plan["zone"]
    shift = _shift(zone)
    anchor = site.get("anchor") or plan["anchor"]
    origin = site.get("origin") or {}
    place = [
        as_int(anchor.get(axis), 0) + shift[index] - as_int(origin.get(axis), 0)
        for index, axis in enumerate(("x", "y", "z"))
    ]
    return {"zone": zone, "shift": shift, "place": place, "max_cells": MAX_CELLS}


def _zone_columns(plan, site):
    """把扫描结果裁到建造区，按建造区坐标给出每列的 (地面 y, 地表方块, 地上遮挡数)。

    地面 y 是 "?" 时那一列区块没加载，是 "-" 时扫描盒里没有地面。
    """
    zone = plan["zone"]
    placement = _placement(plan, site)
    ox, oy, oz = placement["place"]
    size = site.get("size") or [0, 0, 0]
    ground = site.get("ground") or []
    surface = site.get("surface") or []
    cover = site.get("cover") or []
    palette = site.get("palette") or []
    rows = []
    for z in range(zone[2]):
        row = []
        for x in range(zone[0]):
            sx = ox + x
            sz = oz + z
            if sx < 0 or sz < 0 or sx >= size[0] or sz >= size[2]:
                row.append(("?", "", 0))
                continue
            index = sz * size[0] + sx
            height = as_int(ground[index], -1) if index < len(ground) else -1
            state = as_int(surface[index], -1) if index < len(surface) else -1
            name = palette[state] if 0 <= state < len(palette) else ""
            bracket = name.find("[")
            name = name[:bracket] if bracket >= 0 else name
            if height == -2:
                y = "?"
            elif height < 0:
                y = "-"
            else:
                y = height - oy
            row.append((y, name, as_int(cover[index], 0) if index < len(cover) else 0))
        rows.append(row)
    return rows


def _site_text(plan, site):
    """建造区的地面高度、地表方块与遮挡三张网格。"""
    zone = plan["zone"]
    rows = _zone_columns(plan, site)
    header = "    " + " ".join(f"{x % 100:>2}" for x in range(zone[0]))

    heights = [header]
    for z, row in enumerate(rows):
        cells = []
        for y, name, _ in row:
            if isinstance(y, str):
                cells.append(f" {y}")
            elif y < 0:
                cells.append(" -")
            elif y >= zone[1]:
                cells.append(" ^")
            else:
                cells.append(f"{y:>2}")
        heights.append(f"{z:>2}: " + " ".join(cells))

    counts = {}
    for row in rows:
        for _, name, _ in row:
            if name:
                counts[name] = counts.get(name, 0) + 1
    letters = "ABCDEFGHIJKLMNOPQRSTUVWXYZ"
    legend = {}
    for name, _ in sorted(counts.items(), key=lambda pair: -pair[1]):
        if len(legend) >= len(letters):
            break
        legend[name] = letters[len(legend)]
    surfaces = []
    for z, row in enumerate(rows):
        surfaces.append(f"{z:>2}: " + " ".join(f" {legend.get(name, '?')}" for _, name, _ in row))
    legend_text = "；".join(f"{letter}={item_name(name)}（{name}）" for name, letter in legend.items())

    covered = any(amount > 0 for row in rows for _, _, amount in row)
    parts = [
        f"【建造区地面高度】{GROUND_HINT}",
        "\n".join(heights),
        f"【地表方块】同样的网格。{legend_text or '没有扫到地表'}",
        "\n".join(surfaces),
    ]
    if covered:
        obstacles = [f"{z:>2}: " + " ".join(" T" if amount > 0 else " ." for _, _, amount in row) for z, row in enumerate(rows)]
        parts.append("【地上遮挡】T 表示这一列地面以上还有树、原木或别的方块，盖在那里要先拆掉；. 是空的。")
        parts.append("\n".join(obstacles))
    if as_int(site.get("unloaded_columns"), 0) > 0:
        parts.append("有一部分区块没加载，网格里标 ? 的地方地形未知。")
    return "\n".join(parts)


def _system_prompt(plan):
    zone = plan["zone"]
    scale = plan["scale"]
    center_x = zone[0] // 2
    center_z = zone[2] // 2
    return (
        f"你是 LingChat 的建筑导演，按 {SKILL} 写一段 recipe，把玩家想要的建筑放进现场的建造区。"
        "你只做设计，不替角色说话，也不直接改世界。\n"
        "\n"
        "【建造区】\n"
        f"- 结构尺寸固定为 [{zone[0]}, {zone[1]}, {zone[2]}]：api.createStructure([{zone[0]}, {zone[1]}, {zone[2]}])，一格都不能差。\n"
        f"- x 向东、y 向上、z 向南；x={center_x}、z={center_z} 那一列正对主人指着的那格地面。\n"
        f"- y={BASE - 1} 是那格地面所在的层，y={BASE} 起是地面以上；y=0 到 y={BASE - 2} 留给低洼处往下补地基。\n"
        "- 用户消息里有建造区每一列的地面高度、地表方块与地上遮挡，照着它放地基，让建筑贴合地形。\n"
        "- 建筑不必占满建造区，空着的地方不放方块即可；不要用空气填满整个区域，空气会清掉现场原有的方块。\n"
        "\n"
        "【限制】\n"
        f"- 规模 {scale['level']}：建筑本身不超过 {scale['width']}×{scale['height']}×{scale['depth']}（宽×高×深）。\n"
        f"- 全部非空气方块不超过 {MAX_CELLS} 块；墙与屋顶做空心，少用大块实心体。\n"
        "- 只用原版方块；不要用岩浆、火、TNT、命令方块这类危险或非生存方块。\n"
        "- 材料不用考虑她的背包，按建筑本身需要挑方块。\n"
        "\n"
        "【流程】\n"
        "1. 需要查 helper 细节时用 skill_read 读 references/recipe-api.md；不要读 default-pack-block-states.md。\n"
        f"2. 写好 recipe 后调用 {SUBMIT_TOOL}，整个任务只调用一次。\n"
        "3. summary 用一句中文说明建的是什么、多大、主要材料。"
    )


def _request_prompt(plan, site, problem, recipe):
    """本次任务的用户消息：愿望、规模与现场；重试时附上一版的问题。最近对话由宿主追加。"""
    zone = plan["zone"]
    scale = plan["scale"]
    parts = [
        f"【建筑愿望】\n{plan['wish']}",
        f"【规模】\n{scale['level']}，建筑不超过 {scale['width']}×{scale['height']}×{scale['depth']}；"
        f"建造区 [{zone[0]}, {zone[1]}, {zone[2]}]。",
        _site_text(plan, site),
    ]
    if problem:
        parts.append(f"【上一版的问题】\n{problem[:2000]}")
        if recipe:
            parts.append(f"【上一版 recipe】\n```js\n{recipe[:RECIPE_ECHO_LIMIT]}\n```")
        parts.append("改掉上面的问题后重新提交完整的 recipe。")
    return "\n\n".join(parts)


def _parse_scale(args):
    """把工具的扁平参数收成 scale 对象。返回 (对象, 错误说明)。"""
    raw = args.get("scale")
    level = raw.strip().lower() if isinstance(raw, str) else ""
    if level not in LEVEL_LIMITS:
        level = DEFAULT_LEVEL
    limit = LEVEL_LIMITS[level]

    dims = {}
    for key in ("width", "height", "depth"):
        value = args.get(key)
        if value is None or value == "":
            dims[key] = None
            continue
        number = as_int(value, 0)
        if number <= 0:
            return None, f"{key} 必须是正整数"
        if number > limit:
            return None, f"{level} 规模的 {key} 不能超过 {limit}（收到 {number}）"
        dims[key] = number

    if level == "custom":
        missing = [key for key, value in dims.items() if value is None]
        if missing:
            return None, "custom 规模需要同时给出 width、height、depth"
    for key, value in dims.items():
        if value is None:
            dims[key] = limit
    return {"level": level, **dims}, ""


def _script_error(result, fallback):
    """脚本失败的说法：优先取 stderr 最后几行，那是 recipe 报错或校验结论。"""
    stderr = (result.get("stderr") or "").strip()
    if stderr:
        lines = [line for line in stderr.splitlines() if line.strip()]
        return "\n".join(lines[-6:])[-1200:]
    return result.get("error") or fallback


def _last_json(stdout):
    for line in reversed((stdout or "").splitlines()):
        line = line.strip()
        if line.startswith("{"):
            try:
                value = json.loads(line)
            except ValueError:
                continue
            if isinstance(value, dict):
                return value
    return {}


def _short_name(summary):
    """导演摘要的第一句当建筑名：施工旁白会把它夹在句子里，带逗号读着别扭。"""
    name = (summary or "").strip()
    for mark in ("，", "。", "；", ",", ";", "."):
        cut = name.find(mark)
        if cut > 0:
            name = name[:cut].strip()
            break
    return name[:40] or "刚构思好的建筑"


def _materials_text(materials):
    listed = []
    for one in (materials or [])[:4]:
        if isinstance(one, dict) and one.get("block"):
            listed.append(f"{item_name(one['block'])}{as_int(one.get('count'), 0)}")
    return "主要用" + "、".join(listed) if listed else "材料未知"


TOOLS = {
    "maid_plan_building": plan_building,
}
