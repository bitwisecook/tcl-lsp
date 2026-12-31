#!/bin/bash
# ci-extra.sh CHECKOUT [JOB...]: CI jobs that a normal full run leaves out, one after the other.
# Logs: /tmp/ci-extra/. Needs /root/.cargo/bin in PATH and rust/.deps, as every build here.
set -u
R=$(realpath "$1"); shift; cd "$R" || exit 2; L=/tmp/ci-extra; mkdir -p $L; export LC_ALL=C.UTF-8; bad=0
[ $# -eq 0 ] && set -- python report studio deny doctest heavy spectcl cext wasm wasi web
tools(){ # the versions that ci.yml names
    B=${CARGO_HOME:-$HOME/.cargo}/bin; G=https://github.com; T=x86_64-unknown-linux-musl; D=$(mktemp -d)
    W=$(sed -n 's/.*wasm-bindgen-cli@//p' .github/workflows/ci.yml | head -1); C=$(sed -n 's/.*cargo-deny@//p' .github/workflows/ci.yml | head -1)
    [ "$(wasm-bindgen --version 2>/dev/null)" = "wasm-bindgen $W" ] || { curl -fsSL $G/wasm-bindgen/wasm-bindgen/releases/download/$W/wasm-bindgen-$W-$T.tar.gz | tar xz -C "$D"; cp "$D"/wasm-bindgen-*/wasm-bindgen{,-test-runner} "$B"; }
    command -v cargo-deny >/dev/null || { curl -fsSL $G/EmbarkStudios/cargo-deny/releases/download/$C/cargo-deny-$C-$T.tar.gz | tar xz -C "$D"; cp "$D"/cargo-deny-*/cargo-deny "$B"; }
    rm -r "$D"
}
tools
web_browser(){ # the installed Chromium under the build number that the test runner's Playwright asks for
    export PLAYWRIGHT_BROWSERS_PATH=/tmp/ci-extra/browsers; mkdir -p $PLAYWRIGHT_BROWSERS_PATH
    N=$(node -p 'JSON.parse(require("fs").readFileSync(require("path").join(require("path").dirname(require.resolve("playwright-core/package.json")),"browsers.json"))).browsers.find(b=>b.name=="chromium-headless-shell").revision')
    H=$(ls -d /opt/pw-browsers/chromium_headless_shell-*/ | tail -1); ln -sfn "$H" $PLAYWRIGHT_BROWSERS_PATH/chromium_headless_shell-$N
}
job(){
    case $1 in
    python) make lint-py typecheck-py test-py-engine;;
    report) make typecheck-report-ts lint-report-ts check-report-assets;;
    studio) make typecheck-spec-studio-ts lint-spec-studio-ts spec-studio-assets spec-studio-test;;
    deny) bash scripts/dev/cargo-deny-all.sh;;
    doctest) cd rust && cargo test --workspace --all-features --doc --no-fail-fast;;
    heavy) cd rust && cargo test -p tcl-irule-test -p f5-cli -p tcl-fuzz --all-features --no-fail-fast;;
    spectcl) make test-spectcl-compat;;
    cext) TCL_REQUIRE_WASM_LINK=1 make check-c-extension-wasm;;
    wasm) make lsp-server-wasm-test;;
    wasi) make lsp-server-wasi-test;;
    web) make lsp-server-wasm && cd editors/vscode && node scripts/copy-web-assets.cjs --require && web_browser && timeout 600 npm run test:web;;
    jetbrains) make test-jetbrains;;
    esac
}
for j in "$@"; do
    ( job "$j" ) > $L/$j.log 2>&1; r=$?; [ $r -eq 0 ] || bad=1
    echo "$(date -u +%T) $j: exit $r"
done
exit $bad
