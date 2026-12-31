# VS Code tests in our containers

CI runs them on every pull request. They are part of every own full run from now on.

    cd CHECKOUT/rust && cargo build -p tcl-lsp-server -p tcl-cli --bins   # target/debug
    bash /mnt/project-files/release-2.2.8/vscode-tests.sh CHECKOUT          # all parts, 2.5 minutes
    bash /mnt/project-files/release-2.2.8/vscode-tests.sh CHECKOUT 2 3      # some parts

- Without this folder: `git show origin/claude/2.2.8-08-vscode-howto:vscode-tests.sh > /tmp/vscode-tests.sh`.
- Parts: `lint` (ESLint and the partition check), `1` `2` `3` (CI's `test-ext-partition`), `multi` (`test-ext-multi-folder`). Exit 0 means that all passed. Logs: `/tmp/vscode-tests/`.
- Needs Node 26, `xvfb-run` and the network's access to `update.code.visualstudio.com` and `registry.npmjs.org` (all there in our containers). `make` installs the npm packages and VS Code by itself.
- `make test-ext` alone fails here, because the Makefile gets Mermaid from a CDN that is blocked. The script takes the same file and version from npm.
- "agent-proxy" lines about marketplace or telemetry hosts are harmless.
- On d45f85a8c0 the script shows the same failures as CI: `Get` twice, `target` once (repaired by 06), and the `callerFrameCluster` list (667e203c9f).

# The other CI jobs that a full run leaves out

    bash /mnt/project-files/release-2.2.8/ci-extra.sh CHECKOUT              # all, one after the other
    bash /mnt/project-files/release-2.2.8/ci-extra.sh CHECKOUT deny web     # some

`python` (Ruff, types, engine tests), `report` and `studio` (web frontends), `deny` (cargo-deny), `doctest`, `heavy` (tcl-irule-test, f5-cli, tcl-fuzz with all features), `spectcl`, `cext` (C header), `wasm` and `wasi` (the server as WebAssembly), `web` (VS Code for the web). `jetbrains` only when named.

- Exit 0 means that all passed. Logs: `/tmp/ci-extra/`. A first run builds for about 30 minutes, most of it for `wasi`, `wasm` and `web`.
- The script gets `wasm-bindgen` and `cargo-deny` from their GitHub releases, in the versions of `ci.yml`.
- `web` uses the Chromium of the container under the build number that Playwright asks for. Don't run `playwright install`.
- `jetbrains` (`make test-jetbrains`) fails in the cloud: it asks `data.services.jetbrains.com` for the IDE, and that host is blocked. CI runs these tests only for a release tag, so run them on `dev` before the tag.
