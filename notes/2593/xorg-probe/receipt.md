# Display and VS Code host receipt

CI follows latest stable, not a pinned version. The cache key uses the stable
API response `name`. On 2026-12-07 it returned `1.149.0`, commit
`fd90a6deb021003d28f232fd2199a70348aa3d28`. HEAD on its redirect returned
`content-length: 403288354` bytes. No archive body was downloaded.

```sh
curl -fsSL --max-time 20 https://update.code.visualstudio.com/api/update/linux-x64/stable/latest | python3 -c 'import json,sys; d=json.load(sys.stdin); print("name="+str(d.get("name"))); print("productVersion="+str(d.get("productVersion"))); print("version="+str(d.get("version"))); print("url="+str(d.get("url")))'
curl -sIL --max-time 20 https://update.code.visualstudio.com/latest/linux-x64/stable | rg -i '^(HTTP/|location:|content-length:)'
```

The repository single-root harness uses @vscode/test-electron `runTests` with
`--disable-extensions` and private `--user-data-dir`; the standalone probe does
likewise. Installed test-electron adds `--no-sandbox`, `--disable-gpu-sandbox`,
`--disable-updates`, `--skip-welcome`, `--skip-release-notes`,
`--no-cached-data` and `--disable-workspace-trust`. These are repository
harness defaults, not separately injected flags. The probe now requires
`TCL_PARITY_VSCODE` and passes it as `vscodeExecutablePath`, preventing any
implicit host download. Actual Electron launch has not been tested.

Existing dummy-driver config: `/tmp/tcl-since-225/2593/xorg-probe/xorg.conf`.
The following started an X server, verified the X11 connection and stopped it;
no external browser preview or user desktop was opened:

```sh
/usr/lib/xorg/Xorg :183 -config /tmp/tcl-since-225/2593/xorg-probe/xorg.conf -noreset -nolisten tcp -logfile /tmp/tcl-since-225/2593/xorg-probe/Xorg.log > /tmp/tcl-since-225/2593/xorg-probe/stdout.log 2>&1 & task_xorg=$!
for ((i=0;i<30;i++)); do if [ -S /tmp/.X11-unix/X183 ]; then break; fi; if ! kill -0 "$task_xorg" 2>/dev/null; then break; fi; sleep 0.1; done
DISPLAY=:183 xdpyinfo | head -15
kill "$task_xorg"
wait "$task_xorg" || true
```

The server reported missing DBus and mouse/keyboard modules but xdpyinfo
connected, and Xorg terminated successfully. This confirms X11 only, not the
VS Code Electron launch. Workspace overlay was 1.4 GiB free and /tmp 159 MiB
free during this receipt; provision the host only after reserving build space.
