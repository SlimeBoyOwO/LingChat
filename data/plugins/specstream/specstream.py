"""SpecStream 插件：联网搜索。

依赖宿主注入的 plugin_host.http_get（复用 reqwest，Android 兼容）。
api_key 从环境变量 SPECSTREAM_API_KEY 读取（与 tavily 插件一致），
请求头为 Authorization: Bearer <api_key>。
ctx 是 dict：用 ctx["tool_name"] / ctx["args"] / ctx["env"] 访问。
"""

from plugin_host import http_get

SEARCH_URL = "https://api.specstream.ai/v1/web-search"
MAX_RESULTS_CAP = 20
SNIPPET_MAX_CHARS = 1000


def run(ctx):
    """插件入口：按 ctx["tool_name"] 分派。"""
    tool = ctx["tool_name"]
    if tool == "specstream_search":
        return _search(ctx)
    return {"ok": False, "error": {"code": "unknown_tool", "message": "未知工具" + tool}}


def _search(ctx):
    key = ctx["env"].get("SPECSTREAM_API_KEY")
    if not key:
        return {
            "ok": False,
            "error": {"code": "missing_api_key", "message": "缺少环境变量 SPECSTREAM_API_KEY"},
        }
    args = ctx["args"]
    max_results = _clamp(args.get("max_results", 5))
    headers = {"Authorization": "Bearer " + key}
    # 宿主的 query 参数只接受字符串值；speed=fast 走快速档
    query = {"q": args["query"], "num": str(max_results), "speed": "fast"}
    data = http_get(SEARCH_URL, query=query, headers=headers, timeout_ms=30000)
    # http_host 把响应包成 {status, ok, body}；网络失败时只有 {ok: False, error}
    body_resp = data.get("body")
    if not isinstance(body_resp, dict):
        body_resp = {}
    if not data.get("ok"):
        return {"ok": False, "error": _error(data, body_resp), "status": data.get("status")}
    # SpecStream 的结果在 body.data.sources 里，不在顶层
    payload = body_resp.get("data") or {}
    results = []
    for r in payload.get("sources", []) or []:
        if not r.get("url"):
            continue
        content = r.get("snippet") or " ".join(r.get("highlights") or [])
        results.append(
            {
                "title": r.get("title"),
                "url": r.get("url"),
                "content": content[:SNIPPET_MAX_CHARS],
                "published": r.get("published"),
            }
        )
    return {"ok": True, "results": results[:max_results]}


def _clamp(value):
    try:
        n = int(value)
    except (TypeError, ValueError):
        n = 5
    return max(1, min(n, MAX_RESULTS_CAP))


def _error(data, body_resp):
    """取 SpecStream 错误体里的 error.message（401 Key 无效 / 402 额度不足 / 429 繁忙）。"""
    err = body_resp.get("error")
    if isinstance(err, dict) and err.get("message"):
        return {"code": err.get("code") or "http_error", "message": err["message"]}
    if data.get("error"):
        return {"code": "request_failed", "message": str(data["error"])}
    return {"code": "http_error", "message": "HTTP " + str(data.get("status"))}
