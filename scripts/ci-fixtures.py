"""Run the Windows provider suite and CLI against a disposable local API."""
import json
import os
from pathlib import Path
import runpy
import subprocess
import tempfile
import threading
from http.server import ThreadingHTTPServer


SCRIPTS = Path(__file__).resolve().parent
WINDOWS = SCRIPTS.parent / "windows"


def check(home):
    env = dict(os.environ, LIMITA_FAKE_PROVIDERS="1", LIMITA_DEMO_HOME=str(home),
               LIMITA_CODEX_CLI=str(SCRIPTS / "fake-codex.cmd"), LIMITA_FAKE_CODEX="pro",
               LIMITA_CLAUDE_API="", LIMITA_DEEPSEEK_API="",
               LIMITA_RESET_FEED_CODEX="", LIMITA_RESET_FEED_CLAUDE="")
    subprocess.run(["cargo", "test", "--locked", "-p", "limita-core", "--",
                    "--ignored", "--exact", "providers::tests::local_fake_api"],
                   cwd=WINDOWS, env=env, check=True, timeout=180)
    output = subprocess.check_output(
        [WINDOWS / "target/debug/limita-cli.exe", "--dump"], env=env, timeout=45, encoding="utf-8",
    )
    panel = json.loads(output[output.index("\n{") + 1:])
    services = {service["id"]: service for service in panel["services"]}
    for service in ("claude", "codex", "deepseek"):
        if services[service]["status"] != "LIVE DATA":
            raise RuntimeError(f"No live fixture data for {service}")
    if str(home) not in output or home.exists():
        raise RuntimeError("--dump escaped the demo home or created local files")


if __name__ == "__main__":
    subprocess.run(["cargo", "build", "--locked", "-p", "limita-cli"], cwd=WINDOWS, check=True)
    # No production profile is opened or queried in discovery mode.
    discovery = subprocess.check_output(
        [WINDOWS / "target/debug/limita-cli.exe", "--dump"],
        env=dict(os.environ, LIMITA_FAKE_PROVIDERS="0"), timeout=15, encoding="utf-8",
    )
    if json.loads(discovery[discovery.index("\n{") + 1:])["mode"] != "discovery":
        raise RuntimeError("The default dump must skip provider access")
    fixtures = runpy.run_path(str(SCRIPTS / "fake-api.py"))
    with ThreadingHTTPServer(("127.0.0.1", fixtures["PORT"]), fixtures["Handler"]) as server:
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            with tempfile.TemporaryDirectory() as root:
                check(Path(root) / "demo")
        finally:
            server.shutdown()
            thread.join()
