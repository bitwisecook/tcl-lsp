#!/bin/bash
# rcprep.sh SHA: clean release build of SHA in /tmp/steward-rc, then the external-report replay
set -ex; S=$1; W=/tmp/steward-rc; mkdir -p $W; cd $W
export MBX_DISABLE=1 PATH=$HOME/.cargo/bin:$PATH CARGO_BUILD_JOBS=8
[ -d src ] || git clone -q --shared ~/src/tcl-lsp-steward/build src
U=$(git -C ~/src/tcl-lsp-steward/build remote get-url origin); git -C src remote set-url origin "$U"
git -C src fetch -q origin $S; git -C src checkout -q --detach $S
[ -d audit/notes ] || { rm -rf /tmp/steward-rc/audit; git clone -q --depth 1 -b codex/audit-checkpoint-166b8926 "$U" audit; }; git -C audit fetch -q --depth 1 origin codex/audit-checkpoint-166b8926; git -C audit checkout -q --detach FETCH_HEAD
[ -d jimtcl ] || git clone -q --depth 1 -b 0.84 https://github.com/msteveb/jimtcl jimtcl
git -C jimtcl rev-parse HEAD; [ -x jimtcl/jimsh ] || (cd jimtcl; ./configure >/dev/null; make -j8 >/dev/null 2>&1)
cd src; rm -rf target; bash scripts/dev/sync-bigip-control-rs.sh >/dev/null 2>&1 || echo "sync failed"
GIT_HASH=$(git rev-parse --short=8 HEAD) TCL_LSP_VERSION=2.2.8-rc.2 nice cargo build --locked --release -p tcl-cli -p tcl-lsp-server 2>&1 | tail -2
target/release/tcl --version; git status --short | head; echo RCBUILT
