"""Serve the desktop UI with an isolated, disposable personal library."""
import argparse
import importlib
import json
import os
from pathlib import Path
import subprocess
import tempfile

root = Path(__file__).resolve().parents[1]
verify = importlib.import_module("verify-personal")

examples = (
    "我开发 Clumsies。", "我维护 Atlas。", "Atlas 使用 Rust。", "Atlas 的数据库是 PostgreSQL。",
    "黎川开发 Atlas。", "黎川就职于原野工作室。", "林然就职于原野工作室。", "林然维护 Stream。",
    "Stream 使用 Rust。", "Stream 使用 Svelte。", "梁青开发 Stream。", "Clumsies 使用 Rust。",
    "Clumsies 使用 React。", "我开发 Glimpse。", "Glimpse 使用 React。", "Glimpse 使用 Tauri。",
    "沈宁维护 Glimpse。", "沈宁就职于白桦设计。", "Glimpse 的数据库是 SQLite。", "Clumsies 又叫小笨熊。",
    "以后比较方案时，先给我一张对比表。", "以后默认用中文回答。", "Clumsies 使用 Tauri。",
    "林然维护 Clumsies。", "Clumsies 的数据库是 HawDB。",
    "Tauri 的标签是桌面框架。", "Glimpse 的发布渠道是内测。",
)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--setup", action="store_true", help="Show onboarding after the first conversation")
    parser.add_argument("--port", type=int, default=1421)
    args = parser.parse_args()
    if not 1024 <= args.port <= 65535:
        parser.error("Use a local port between 1024 and 65535")
    os.environ["NO_PROXY"] = "localhost,127.0.0.1"
    subprocess.run(["cargo", "build", "--locked", "--bins", "-p", "clumsies",
                    "-p", "clumsiesd", "-p", "server"], cwd=root, check=True)
    subprocess.run(["cargo", "build", "--locked", "-p", "clumsies-bridge",
                    "--example", "desktop-preview"], cwd=root, check=True)
    metadata = json.loads(verify.command("cargo", "metadata", "--format-version", "1", "--no-deps"))
    binary = Path(metadata["target_directory"]) / "debug"
    bridge = binary / "examples" / ("desktop-preview.exe" if os.name == "nt" else "desktop-preview")
    print("正在建立临时示例库。停止预览后将清除示例及更改。", flush=True)
    with tempfile.TemporaryDirectory(prefix="clumsies-preview-") as directory:
        work = Path(directory).resolve()
        with verify.providers() as (port, inbox), verify.cloud(binary, work, port) as (origin, _):
            device = verify.Device(binary, work / "sample", origin)
            device.run("status")
            try:
                verify.email_login(device, inbox, "example@example.org")
                device.run("connect", "codex")
                if args.setup:
                    device.event("prompt", "example-first", "prompt", "帮我看看今天的日程。")
                else:
                    for i, text in enumerate(examples):
                        device.event("observe", f"example-{i}", "item", text, "--actor", "user", "--project", "Clumsies")
                    device.event("prompt", "example-next", "prompt", "Clumsies 用了什么数据库？", "--project", "Clumsies")
                device.sync()
                env = {**verify.clean_environment(), "CLUMSIES_PREVIEW_BRIDGE": str(bridge),
                       "CLUMSIES_PREVIEW_PORT": str(args.port),
                       "CLUMSIES_PREVIEW_HOME": device.env["CLUMSIES_HOME"]}
                subprocess.run(["node", "scripts/preview.mjs"], cwd=root / "apps/desktop",
                               env=env, check=True)
            finally:
                device.stop()


if __name__ == "__main__":
    try:
        main()
    except KeyboardInterrupt:
        pass
