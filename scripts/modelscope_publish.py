#!/usr/bin/env python3
"""把本地构建产物上传到 ModelScope 镜像仓库的指定子目录。

依赖魔搭官方 SDK（pip install modelscope）。删除旧文件不在这里做，
由工作流用 git 处理，因为魔搭的 SDK token 没有删除权限。

用法:
    python3 scripts/modelscope_publish.py <本地目录> <仓库内子路径>
    # 例: python3 scripts/modelscope_publish.py dist v0.4.7

环境变量:
    MODELSCOPE_ACCESS_TOKEN  必填，魔搭访问令牌
    MODELSCOPE_REPO_ID       可选，默认 lingchat-research-studio/LingChat-release-mirror
"""

import os
import sys

REPO_ID = os.environ.get(
    "MODELSCOPE_REPO_ID", "lingchat-research-studio/LingChat-release-mirror"
)


def main():
    if len(sys.argv) != 3:
        print("用法: modelscope_publish.py <本地目录> <仓库内子路径>", file=sys.stderr)
        sys.exit(1)

    folder_path, path_in_repo = sys.argv[1], sys.argv[2].strip("/")
    token = os.environ.get("MODELSCOPE_ACCESS_TOKEN", "")
    if not token:
        print("缺少环境变量 MODELSCOPE_ACCESS_TOKEN", file=sys.stderr)
        sys.exit(1)

    if not os.path.isdir(folder_path):
        print(f"本地目录不存在: {folder_path}", file=sys.stderr)
        sys.exit(1)
    if not any(os.scandir(folder_path)):
        print(f"本地目录为空，没有可上传的产物: {folder_path}", file=sys.stderr)
        sys.exit(1)

    from modelscope.hub.api import HubApi

    api = HubApi()
    api.login(token)
    print(f"上传 {folder_path} -> {REPO_ID}/{path_in_repo}")
    api.upload_folder(
        repo_id=REPO_ID,
        folder_path=folder_path,
        path_in_repo=path_in_repo,
        repo_type="model",
        commit_message=f"Release {path_in_repo}",
    )
    print(f"完成: {REPO_ID}/{path_in_repo}")


if __name__ == "__main__":
    main()
