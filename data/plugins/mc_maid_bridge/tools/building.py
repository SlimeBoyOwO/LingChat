"""建筑工具：把蓝图格子交给模组施工、被打断后接着盖、垫脚测试柱，以及进度查询。

施工帧立刻返回，模组按 tick 一块块放，够不着、被打断或盖完才通过事件旁白再叫 LLM。
蓝图那条链在 `tools/blueprint.py`，完成后用这里的 `send_build` 交给模组；
进度查询在没有施工时退回导演任务进度。
"""

from plugin_host import director_task_status

from bridge import ask, ready
from naming import names, narrate
from tools.common import ACTION_TIMEOUT_MS, STATE_TIMEOUT_MS
from wording import as_int

STATUS_TOOL = "maid_building_status"
CONTINUE_TOOL = "maid_build_continue"
CLIMB_TOOL = "maid_build_climb_test"

BUILD_FRAME = "maid_build"
# 垫脚测试柱：2×2、8 格高。下面几层从地面够得着，最上面两层只能先垫一块走上去，
# 用来验证施工器「垫一格再走上去」这一条在真机上成不成立。
CLIMB_NAME = "垫脚测试柱"
CLIMB_BLOCK = "minecraft:cobblestone"
CLIMB_SIDE = 2
CLIMB_HEIGHT = 8
# 施工位置由主人准星决定：指着哪一格地面，图纸就以那一格为中心，它上面一格起算施工区。
LOOKED_ANCHOR = {"looked": True}


def _building_status(_ctx):
    """查当前建筑任务：施工进行到哪，或者导演还在不在设计。"""
    progress = _build_progress()
    if progress:
        return {"ok": True, "message": progress}

    result = director_task_status()
    if not result.get("ok"):
        return {"ok": False, "error": result.get("error") or "查不到建筑构思的进度"}

    task = result.get("task")
    maid_name, player_name = names()
    if not isinstance(task, dict):
        return {"ok": True, "message": "现在没有正在构思的建筑。"}

    status = (task.get("status") or "").strip()
    if status == "running":
        return {"ok": True, "message": f"{maid_name}还在为{player_name}构思那座建筑。"}
    if status == "done":
        summary = (task.get("summary") or "").strip()
        if summary:
            return {"ok": True, "message": f"{maid_name}已经构思好了：{summary}。"}
        return {"ok": True, "message": f"{maid_name}已经构思好了。"}
    if status == "failed":
        error = (task.get("error") or "").strip()
        return {
            "ok": True,
            "message": f"上一次构思没能完成，工具执行失败：{error or '没有给出原因'}。",
        }
    return {"ok": True, "message": f"建筑构思的状态是{status or '未知'}。"}


def blueprint():
    """模组手里已经有的图纸：返回 (状态, 建筑名)；没有图纸时是空串对。"""
    response, error = ask({"type": "maid_build_status", "data": {}}, STATE_TIMEOUT_MS)
    if error or response.get("type") != "maid_build_status_result":
        return "", ""
    data = response.get("data") or {}
    status = (data.get("status") or "").strip()
    if status not in ("running", "pending"):
        return "", ""
    return status, (data.get("name") or "").strip() or "房子"


def _build_progress():
    """模组那边的施工进度；没在施工、没盖过或老模组认不出这一帧时返回空串。"""
    response, error = ask({"type": "maid_build_status", "data": {}}, STATE_TIMEOUT_MS)
    if error or response.get("type") != "maid_build_status_result":
        return ""
    data = response.get("data") or {}
    status = (data.get("status") or "").strip()
    name = (data.get("name") or "").strip() or "房子"
    placed = as_int(data.get("placed"), 0)
    total = as_int(data.get("total"), 0)
    maid, _ = names()
    if status == "running":
        return f"{maid}还在盖{name}，已经放了{placed}/{total}块。"
    if status == "pending":
        return f"{maid}把{name}构思好了，还没开工；处理好之后叫她接着盖就行。"
    if status == "done":
        return f"上一座{name}已经盖好了。"
    if status == "partial":
        return f"上一座{name}盖了一部分，放了{placed}/{total}块，还没盖完。"
    if status == "failed":
        return f"上一座{name}没能盖成。"
    return ""


def _build_continue(ctx):
    """回到上一座没盖完的工地接着盖；图纸与进度都在游戏那边。"""
    maid, error = ready(ctx)
    if not maid:
        return {"ok": False, "error": error}

    response, error = ask(
        {"type": BUILD_FRAME, "data": {"maid_id": maid, "resume": True}},
        ACTION_TIMEOUT_MS,
    )
    if error:
        return {"ok": False, "error": error}
    frame = response.get("data") or {}
    if response.get("type") == "error":
        return {"ok": False, "error": narrate(frame.get("message")) or "游戏那边没能接着盖"}
    if not frame.get("accepted"):
        reason = narrate(frame.get("reason")) or "游戏拒绝了这次施工"
        if "不支持" in reason:
            reason = "这个模组版本还不支持接着盖"
        return {"ok": False, "error": reason}

    maid_name, _ = names()
    name = (frame.get("name") or "").strip() or "房子"
    return {"ok": True, "message": f"{maid_name}回到{name}的工地接着盖了；盖好或再卡住她会开口。"}


def _build_climb_test(ctx):
    """施工器的垫脚测试：在主人指着的地方立一根 2×2、8 格高的柱子，顶上两层只能垫上去。"""
    maid, error = ready(ctx)
    if not maid:
        return {"ok": False, "error": error}

    low = -(CLIMB_SIDE // 2)
    cells = [
        {"x": low + x, "y": y, "z": low + z, "block": CLIMB_BLOCK}
        for y in range(CLIMB_HEIGHT)
        for x in range(CLIMB_SIDE)
        for z in range(CLIMB_SIDE)
    ]
    frame, error = send_build(maid, CLIMB_NAME, LOOKED_ANCHOR, cells)
    if error:
        return {"ok": False, "error": error}

    maid_name, _ = names()
    if frame.get("resumed"):
        return {"ok": True, "message": f"{maid_name}回到上次没盖完的{CLIMB_NAME}接着垫去了。"}
    return {
        "ok": True,
        "message": (
            f"{maid_name}在指着的地方立一根{as_int(frame.get('cells'), 0)}块的柱子，"
            f"顶上两层得自己垫上去；盖好或卡住她会开口。"
        ),
    }


def send_build(maid, name, anchor, cells):
    """把一张图纸交给模组施工。返回 (受理结果, 错误说明)。

    anchor 写 {"looked": True} 时由模组按主人准星定位置；写坐标则是精确起点，
    格子里的 y 相对那一格原样起算，模组不再把图纸抬到地面上。
    """
    response, error = ask(
        {
            "type": BUILD_FRAME,
            "data": {"maid_id": maid, "name": name, "anchor": anchor, "cells": cells},
        },
        ACTION_TIMEOUT_MS,
    )
    if error:
        return None, error
    frame = response.get("data") or {}
    if response.get("type") == "error":
        message = narrate(frame.get("message"))
        if "不支持" in (message or ""):
            message = "这个模组版本还不支持盖房子"
        return None, message or "游戏那边没能开始盖"
    if not frame.get("accepted"):
        reason = narrate(frame.get("reason")) or "游戏拒绝了这次施工"
        if "施工起点缺少坐标" in reason:
            reason = "游戏里装的是旧版模组，还不认识按准星定施工位置"
        return None, reason
    return frame, ""


TOOLS = {
    STATUS_TOOL: _building_status,
    CONTINUE_TOOL: _build_continue,
    CLIMB_TOOL: _build_climb_test,
}
