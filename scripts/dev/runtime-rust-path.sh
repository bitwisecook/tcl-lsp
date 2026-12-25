#!/bin/sh
# tcl-lsp — a language server and toolchain for Tcl
# Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
#
# SPDX-License-Identifier: AGPL-3.0-or-later

# Decide whether one repository-relative path can change standalone
# `runtime/rust` semantics. Exit 0 for relevant, 1 for unrelated, and 2 when
# the request itself is unusable so CI can fail closed.
#
# `runtime/rust` is its OWN cargo workspace: the root
# `cargo test --workspace --all-features` never runs its unit suite, and
# `wasm-real-link` builds and links it without executing a single one of those
# tests. So a standalone-runtime semantic regression can land with every root
# partition green unless this classifier catches the change.
#
# The case list below is the runtime's LOCAL PACKAGE CLOSURE (the crate itself
# plus every path dependency `cargo metadata` resolves for it), its external
# Tcl 9 smoke corpus, the test extension it compiles from the shim's tests,
# and the job's build inputs — not a guess.
# `scripts/dev/test-runtime-rust-paths.sh` re-derives that closure from cargo
# and fails if this list has drifted either way, so a new path dependency
# cannot silently stop triggering the job, and an over-broad entry cannot
# silently make every PR pay for it.

set -eu

if [ "$#" -ne 1 ] || [ -z "$1" ]; then
    echo "usage: scripts/dev/runtime-rust-path.sh REPOSITORY_PATH" >&2
    exit 2
fi

PATH_TO_CLASSIFY=$1

case "$PATH_TO_CLASSIFY" in
    # The crate under test.
    runtime/rust/*)
        exit 0
        ;;
    # External golden inputs executed by runtime/rust/tests/tcl9_smoke.rs.
    samples/tcl9_smoke/*.tcl | samples/tcl9_smoke/*.expected)
        exit 0
        ;;
    # The test extension runtime/rust/build.rs compiles and links into
    # runtime/rust/tests/pkga_extension.rs, and the vectors that test shares
    # with the shim's own.
    rust/tcl-cshim/tests/c/pkga.c | rust/tcl-cshim/tests/vectors/pkga.rs)
        exit 0
        ;;
    # Its resolved path-dependency closure. Keep in sync with
    # `cargo metadata --manifest-path runtime/rust/Cargo.toml`; the companion
    # test script is the gate that keeps it honest.
    rust/tcl-bytecode-tables/* | \
    rust/tcl-catalogue/* | \
    rust/tcl-cmd-core/* | \
    rust/tcl-core-types/* | \
    rust/tcl-dialect/* | \
    rust/tcl-dialect-jim/* | \
    rust/tcl-dialect-tcl/* | \
    rust/tcl-engine-api/* | \
    rust/tcl-expr/* | \
    rust/tcl-host-c-abi/* | \
    rust/tcl-host-native/* | \
    rust/tcl-lexer/* | \
    rust/tcl-lib-aes/* | \
    rust/tcl-lib-argparse/* | \
    rust/tcl-lib-ascii85/* | \
    rust/tcl-lib-asn/* | \
    rust/tcl-lib-autoproxy/* | \
    rust/tcl-lib-base32/* | \
    rust/tcl-lib-base32-core/* | \
    rust/tcl-lib-base32-hex/* | \
    rust/tcl-lib-base64/* | \
    rust/tcl-lib-bee/* | \
    rust/tcl-lib-bench/* | \
    rust/tcl-lib-bench-in/* | \
    rust/tcl-lib-bench-out-csv/* | \
    rust/tcl-lib-bench-out-text/* | \
    rust/tcl-lib-bibtex/* | \
    rust/tcl-lib-blowfish/* | \
    rust/tcl-lib-bpf/* | \
    rust/tcl-lib-cksum/* | \
    rust/tcl-lib-clay/* | \
    rust/tcl-lib-cmdline/* | \
    rust/tcl-lib-comm/* | \
    rust/tcl-lib-control/* | \
    rust/tcl-lib-cookiejar/* | \
    rust/tcl-lib-counter/* | \
    rust/tcl-lib-crc16/* | \
    rust/tcl-lib-crc32/* | \
    rust/tcl-lib-cron/* | \
    rust/tcl-lib-csv/* | \
    rust/tcl-lib-debug/* | \
    rust/tcl-lib-defer/* | \
    rust/tcl-lib-des/* | \
    rust/tcl-lib-dns/* | \
    rust/tcl-lib-doctools/* | \
    rust/tcl-lib-doctools-changelog/* | \
    rust/tcl-lib-doctools-cvs/* | \
    rust/tcl-lib-doctools-html-cssdefaults/* | \
    rust/tcl-lib-doctools-idx/* | \
    rust/tcl-lib-doctools-msgcat/* | \
    rust/tcl-lib-doctools-nroff-man-macros/* | \
    rust/tcl-lib-doctools-toc/* | \
    rust/tcl-lib-expect/* | \
    rust/tcl-lib-fileutil/* | \
    rust/tcl-lib-fileutil-magic-cgen/* | \
    rust/tcl-lib-fileutil-magic-filetype/* | \
    rust/tcl-lib-fileutil-magic-rt/* | \
    rust/tcl-lib-fileutil-traverse/* | \
    rust/tcl-lib-ftp/* | \
    rust/tcl-lib-generator/* | \
    rust/tcl-lib-gpx/* | \
    rust/tcl-lib-grammar-fa-op/* | \
    rust/tcl-lib-grammar-me-cpu/* | \
    rust/tcl-lib-grammar-me-cpu-gasm/* | \
    rust/tcl-lib-grammar-me-tcl/* | \
    rust/tcl-lib-grammar-peg-interp/* | \
    rust/tcl-lib-hook/* | \
    rust/tcl-lib-html/* | \
    rust/tcl-lib-htmlparse/* | \
    rust/tcl-lib-http/* | \
    rust/tcl-lib-iapps/* | \
    rust/tcl-lib-imap4/* | \
    rust/tcl-lib-inifile/* | \
    rust/tcl-lib-interp/* | \
    rust/tcl-lib-ip/* | \
    rust/tcl-lib-irc/* | \
    rust/tcl-lib-irules/* | \
    rust/tcl-lib-itcl/* | \
    rust/tcl-lib-javascript/* | \
    rust/tcl-lib-jpeg/* | \
    rust/tcl-lib-json/* | \
    rust/tcl-lib-lambda/* | \
    rust/tcl-lib-ldap/* | \
    rust/tcl-lib-log/* | \
    rust/tcl-lib-logger/* | \
    rust/tcl-lib-logger-utils/* | \
    rust/tcl-lib-map-slippy/* | \
    rust/tcl-lib-mapproj/* | \
    rust/tcl-lib-markdown/* | \
    rust/tcl-lib-math/* | \
    rust/tcl-lib-math-bignum/* | \
    rust/tcl-lib-math-calculus/* | \
    rust/tcl-lib-math-combinatorics/* | \
    rust/tcl-lib-math-complexnumbers/* | \
    rust/tcl-lib-math-constants/* | \
    rust/tcl-lib-math-decimal/* | \
    rust/tcl-lib-math-exact/* | \
    rust/tcl-lib-math-figurate/* | \
    rust/tcl-lib-math-filters/* | \
    rust/tcl-lib-math-fourier/* | \
    rust/tcl-lib-math-fuzzy/* | \
    rust/tcl-lib-math-geometry/* | \
    rust/tcl-lib-math-interpolate/* | \
    rust/tcl-lib-math-linearalgebra/* | \
    rust/tcl-lib-math-optimize/* | \
    rust/tcl-lib-math-pca/* | \
    rust/tcl-lib-math-polynomials/* | \
    rust/tcl-lib-math-probopt/* | \
    rust/tcl-lib-math-rationalfunctions/* | \
    rust/tcl-lib-math-roman/* | \
    rust/tcl-lib-math-special/* | \
    rust/tcl-lib-math-statistics/* | \
    rust/tcl-lib-math-trig/* | \
    rust/tcl-lib-md4/* | \
    rust/tcl-lib-md5/* | \
    rust/tcl-lib-md5crypt/* | \
    rust/tcl-lib-mime/* | \
    rust/tcl-lib-mkdoc/* | \
    rust/tcl-lib-msgcat/* | \
    rust/tcl-lib-multiplexer/* | \
    rust/tcl-lib-nameserv/* | \
    rust/tcl-lib-nameserv-common/* | \
    rust/tcl-lib-nameserv-server/* | \
    rust/tcl-lib-namespacex/* | \
    rust/tcl-lib-ncgi/* | \
    rust/tcl-lib-nettool/* | \
    rust/tcl-lib-nmea/* | \
    rust/tcl-lib-oauth/* | \
    rust/tcl-lib-oo-util/* | \
    rust/tcl-lib-opt/* | \
    rust/tcl-lib-otp/* | \
    rust/tcl-lib-page-pluginmgr/* | \
    rust/tcl-lib-page-util-flow/* | \
    rust/tcl-lib-page-util-norm-lemon/* | \
    rust/tcl-lib-page-util-norm-peg/* | \
    rust/tcl-lib-page-util-peg/* | \
    rust/tcl-lib-page-util-quote/* | \
    rust/tcl-lib-picoirc/* | \
    rust/tcl-lib-pki/* | \
    rust/tcl-lib-platform/* | \
    rust/tcl-lib-platform-shell/* | \
    rust/tcl-lib-png/* | \
    rust/tcl-lib-pop3/* | \
    rust/tcl-lib-processman/* | \
    rust/tcl-lib-profiler/* | \
    rust/tcl-lib-pt-peg/* | \
    rust/tcl-lib-pt-rde/* | \
    rust/tcl-lib-rc4/* | \
    rust/tcl-lib-rcs/* | \
    rust/tcl-lib-report/* | \
    rust/tcl-lib-rest/* | \
    rust/tcl-lib-ripemd128/* | \
    rust/tcl-lib-ripemd160/* | \
    rust/tcl-lib-safe/* | \
    rust/tcl-lib-sasl/* | \
    rust/tcl-lib-sha1/* | \
    rust/tcl-lib-sha256/* | \
    rust/tcl-lib-simulation-annealing/* | \
    rust/tcl-lib-simulation-montecarlo/* | \
    rust/tcl-lib-simulation-random/* | \
    rust/tcl-lib-smtp/* | \
    rust/tcl-lib-smtpd/* | \
    rust/tcl-lib-snit/* | \
    rust/tcl-lib-soundex/* | \
    rust/tcl-lib-spectcl/* | \
    rust/tcl-lib-sslictcl/* | \
    rust/tcl-lib-stdlib-core/* | \
    rust/tcl-lib-stooop/* | \
    rust/tcl-lib-stringprep/* | \
    rust/tcl-lib-struct-disjointset/* | \
    rust/tcl-lib-struct-graph/* | \
    rust/tcl-lib-struct-list/* | \
    rust/tcl-lib-struct-map/* | \
    rust/tcl-lib-struct-matrix/* | \
    rust/tcl-lib-struct-pool/* | \
    rust/tcl-lib-struct-prioqueue/* | \
    rust/tcl-lib-struct-queue/* | \
    rust/tcl-lib-struct-set/* | \
    rust/tcl-lib-struct-stack/* | \
    rust/tcl-lib-struct-tree/* | \
    rust/tcl-lib-sum/* | \
    rust/tcl-lib-tar/* | \
    rust/tcl-lib-tcl-chan-cat/* | \
    rust/tcl-lib-tcl-chan-core/* | \
    rust/tcl-lib-tcl-chan-events/* | \
    rust/tcl-lib-tcl-chan-facade/* | \
    rust/tcl-lib-tcl-chan-fifo/* | \
    rust/tcl-lib-tcl-chan-fifo2/* | \
    rust/tcl-lib-tcl-chan-halfpipe/* | \
    rust/tcl-lib-tcl-chan-memchan/* | \
    rust/tcl-lib-tcl-chan-null/* | \
    rust/tcl-lib-tcl-chan-nullzero/* | \
    rust/tcl-lib-tcl-chan-random/* | \
    rust/tcl-lib-tcl-chan-std/* | \
    rust/tcl-lib-tcl-chan-string/* | \
    rust/tcl-lib-tcl-chan-textwindow/* | \
    rust/tcl-lib-tcl-chan-variable/* | \
    rust/tcl-lib-tcl-chan-zero/* | \
    rust/tcl-lib-tcl-randomseed/* | \
    rust/tcl-lib-tcl-transform-adler32/* | \
    rust/tcl-lib-tcl-transform-base64/* | \
    rust/tcl-lib-tcl-transform-core/* | \
    rust/tcl-lib-tcl-transform-counter/* | \
    rust/tcl-lib-tcl-transform-crc32/* | \
    rust/tcl-lib-tcl-transform-hex/* | \
    rust/tcl-lib-tcl-transform-identity/* | \
    rust/tcl-lib-tcl-transform-limitsize/* | \
    rust/tcl-lib-tcl-transform-observe/* | \
    rust/tcl-lib-tcl-transform-otp/* | \
    rust/tcl-lib-tcl-transform-rot/* | \
    rust/tcl-lib-tcl-transform-spacer/* | \
    rust/tcl-lib-tcl-transform-zlib/* | \
    rust/tcl-lib-tcltest/* | \
    rust/tcl-lib-term-ansi-code/* | \
    rust/tcl-lib-term-ansi-code-attr/* | \
    rust/tcl-lib-term-ansi-code-ctrl/* | \
    rust/tcl-lib-term-ansi-code-macros/* | \
    rust/tcl-lib-term-ansi-ctrl-unix/* | \
    rust/tcl-lib-term-ansi-send/* | \
    rust/tcl-lib-term-send/* | \
    rust/tcl-lib-test-harness/* | \
    rust/tcl-lib-textutil/* | \
    rust/tcl-lib-textutil-adjust/* | \
    rust/tcl-lib-textutil-patch/* | \
    rust/tcl-lib-textutil-repeat/* | \
    rust/tcl-lib-textutil-split/* | \
    rust/tcl-lib-textutil-string/* | \
    rust/tcl-lib-textutil-tabify/* | \
    rust/tcl-lib-textutil-trim/* | \
    rust/tcl-lib-textutil-wcswidth/* | \
    rust/tcl-lib-thread/* | \
    rust/tcl-lib-ticklecharts/* | \
    rust/tcl-lib-tie/* | \
    rust/tcl-lib-tiff/* | \
    rust/tcl-lib-time/* | \
    rust/tcl-lib-tk/* | \
    rust/tcl-lib-tmsh/* | \
    rust/tcl-lib-uevent/* | \
    rust/tcl-lib-unicode/* | \
    rust/tcl-lib-units/* | \
    rust/tcl-lib-uri/* | \
    rust/tcl-lib-uuencode/* | \
    rust/tcl-lib-uuid/* | \
    rust/tcl-lib-websocket/* | \
    rust/tcl-lib-yaml/* | \
    rust/tcl-lib-yencode/* | \
    rust/tcl-lib-zipfile-decode/* | \
    rust/tcl-native-model/* | \
    rust/tcl-numeric/* | \
    rust/tcl-platform/* | \
    rust/tcl-regex/* | \
    rust/tcl-registry/* | \
    rust/tcl-runtime-api/* | \
    rust/tcl-syntax/* | \
    rust/tcl-test-support/* | \
    rust/tcl-value-syntax/* | \
    rust/vendor/unicode-segmentation/*)
        exit 0
        ;;
    # Build inputs and the gate's own definition: a toolchain bump, a lockfile
    # edit, a change to the make target CI invokes, or a change to this
    # classifier or its test all change what the job would do.
    .cargo/config.toml | rust-toolchain.toml | Makefile | \
    .github/workflows/ci.yml | \
    scripts/dev/ensure-test-deps.sh | \
    scripts/dev/tcl-reference-toolchains.sh | \
    .claude/skills/fetch-tcl-source/fetch_tcl_source.sh | \
    scripts/dev/runtime-rust-path.sh | scripts/dev/test-runtime-rust-paths.sh)
        exit 0
        ;;
esac

exit 1
