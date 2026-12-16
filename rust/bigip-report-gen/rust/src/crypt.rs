// tcl-lsp — a language server and toolchain for Tcl
// Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU Affero General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU Affero General Public License for more details.
//
// You should have received a copy of the GNU Affero General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.
//
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Offline, deterministic verification of a stored password hash against a
//! known candidate password — the primitive the Security tab's default-
//! credential check is built on (see [`crate::security`]).
//!
//! Never calls the platform `crypt(3)`: every scheme below is a pure-Rust
//! digest computation, so the native binary, the wasm build and any future
//! backend derive byte-identical results — no `libcrypt`, no `unsafe`, no
//! OS/library version skew. Nothing here logs, renders, or returns the
//! stored hash, the salt, the candidate password, or the derived hash; the
//! only thing a caller ever sees is a [`Verdict`].
//!
//! # Supported schemes
//!
//! | Prefix | Scheme | Source |
//! |---|---|---|
//! | `$6$` | SHA-512-crypt | [`sha_crypt`] (`RustCrypto`) |
//! | `$5$` | SHA-256-crypt | [`sha_crypt`] (`RustCrypto`) |
//! | `$1$` | MD5-crypt (FreeBSD/glibc) | [`md5crypt`] |
//!
//! `$6$`/`$5$` are what a current BIG-IP (TMOS 11+, glibc `libcrypt`) stores
//! for `auth user … encrypted-password` and for `/etc/shadow` entries in a
//! UCS; `$1$` remains for older estates and third-party accounts migrated
//! from earlier Linux/BSD systems.
//!
//! # Deliberately unsupported (fail closed, never guessed)
//!
//! Traditional Seventh-Edition Unix DES-crypt (bare 13-character hashes with
//! no `$scheme$` prefix), `BSDi` extended DES-crypt, Apache's `$apr1$`
//! variant, bcrypt (`$2a$`/`$2b$`/`$2y$`) and any other/unrecognised
//! representation are reported as [`Verdict::Unsupported`] — the finding is
//! "could not inspect", never a guess: unsupported or malformed formats fail
//! closed and must never produce false positives. Classic DES-crypt in
//! particular is rare on a modern BIG-IP
//! (TMOS defaults to SHA-512-crypt) and its crypt(3) variant folds the salt
//! into a modified DES expansion permutation rather than just keying
//! standard DES, so — lacking an audited pure-Rust implementation — it is
//! left uninspected rather than hand-rolled.
//!
//! F5's own `$M$…` master-key envelope (see [`tcl_f5mku`]) is a different
//! thing entirely: it wraps *secrets* (RADIUS/LDAP/monitor passwords, key
//! passphrases), never the local-account login hash, so it never appears in
//! `encrypted-password` and is out of scope here.

use sha_crypt::password_hash;
use sha_crypt::{PasswordVerifier, ShaCrypt};
use subtle::ConstantTimeEq;

/// The outcome of comparing a stored password-hash string against a known
/// candidate password.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// The candidate password verifies against the stored hash.
    Match,
    /// The stored hash is in a supported scheme, but the candidate does not
    /// verify against it.
    NoMatch,
    /// The stored value marks the account as locked / passwordless (`*`,
    /// `!`, `!!`) or empty — there is no credential to compare a candidate
    /// against.
    NotApplicable,
    /// The stored value is in a scheme this module does not implement (or is
    /// not a recognisable hash at all). Never treated as a match or a
    /// non-match — the caller must render this as "could not inspect".
    Unsupported,
}

/// Shadow/tmsh sentinels meaning "this account has no usable password" —
/// never a hash to compare against.
const LOCKED_SENTINELS: [&str; 4] = ["*", "!", "!!", "x"];

/// Verify `candidate` against `stored` (a `auth user … encrypted-password` or
/// `/etc/shadow` field value), returning a [`Verdict`] and never the stored
/// hash, its salt, or the derived hash.
#[must_use]
pub fn verify(stored: &str, candidate: &str) -> Verdict {
    let stored = stored.trim();
    if stored.is_empty() || LOCKED_SENTINELS.contains(&stored) {
        return Verdict::NotApplicable;
    }

    if let Some(rest) = stored.strip_prefix("$1$") {
        return match md5_crypt_verify(rest, candidate) {
            Some(true) => Verdict::Match,
            Some(false) => Verdict::NoMatch,
            None => Verdict::Unsupported,
        };
    }

    if stored.starts_with("$5$") || stored.starts_with("$6$") {
        let sha = ShaCrypt::default();
        return match sha.verify_password(candidate.as_bytes(), stored) {
            Ok(()) => Verdict::Match,
            Err(password_hash::Error::PasswordInvalid) => Verdict::NoMatch,
            // Any other error (bad params, malformed field count, …) means
            // the stored text isn't actually a well-formed sha-crypt hash —
            // fail closed rather than guess.
            Err(_) => Verdict::Unsupported,
        };
    }

    Verdict::Unsupported
}

/// Verify a legacy MD5-crypt checksum using the first eight bytes of the salt.
fn md5_crypt_verify(rest: &str, candidate: &str) -> Option<bool> {
    let (salt, checksum) = rest.split_once('$')?;
    let valid_character =
        |character: u8| character.is_ascii_alphanumeric() || matches!(character, b'.' | b'/');
    if checksum.len() != 22
        || !checksum.bytes().all(valid_character)
        || !matches!(checksum.as_bytes().last(), Some(b'.' | b'/' | b'0' | b'1'))
    {
        return None;
    }
    let salt = &salt.as_bytes()[..salt.len().min(8)];
    let computed = md5crypt::md5crypt(candidate.as_bytes(), salt);
    let computed_checksum = computed.rsplit(|&byte| byte == b'$').next()?;
    Some(computed_checksum.ct_eq(checksum.as_bytes()).into())
}

#[cfg(test)]
mod tests {
    use super::*;

    // Ground truth captured from glibc `crypt(3)` via
    // `python3 -c 'import crypt; print(crypt.crypt(pw, salt))'`.

    #[test]
    fn md5_crypt_matches_glibc() {
        for (hash, password) in [
            ("$1$abcdefgh$9aR4aM1iehMtluq/alSdu0", "default"),
            ("$1$saltsalt$Y3BMhxQHmg7scgLILa56u1", "admin"),
            ("$1$abcdefgh$M55TzYaaccxVGbptZWaxX/", ""),
            ("$1$$cVmNS3JBcYsfcdsZnqCys0", "default"),
        ] {
            assert_eq!(verify(hash, password), Verdict::Match);
        }
    }

    #[test]
    fn md5_crypt_accepts_the_original_salt_bytes() {
        // Reference checksums from `openssl passwd -1`, including punctuation
        // and a multibyte character cut by the eight-byte limit.
        for hash in [
            "$1$f5-test!$OgMKKUl.sNQwbddHKwFGu0",
            "$1$abcdefgé$tKcfeeyJzes8XKTcX66M/0",
            "$1$abcdefgh-ignored$9aR4aM1iehMtluq/alSdu0",
        ] {
            assert_eq!(verify(hash, "default"), Verdict::Match);
            assert_eq!(verify(hash, "other"), Verdict::NoMatch);
        }
    }

    #[test]
    fn malformed_md5_crypt_checksum_is_unsupported() {
        for hash in [
            "$1$abcdefgh",
            "$1$abcdefgh$short",
            "$1$abcdefgh$9aR4aM1iehMtluq/alSduA",
        ] {
            assert_eq!(verify(hash, "default"), Verdict::Unsupported);
        }
    }

    #[test]
    fn md5_crypt_default_credentials_match() {
        assert_eq!(
            verify("$1$abcdefgh$9aR4aM1iehMtluq/alSdu0", "default"),
            Verdict::Match
        );
        assert_eq!(
            verify("$1$saltsalt$Y3BMhxQHmg7scgLILa56u1", "admin"),
            Verdict::Match
        );
    }

    #[test]
    fn md5_crypt_non_default_does_not_match() {
        assert_eq!(
            verify("$1$abcdefgh$9aR4aM1iehMtluq/alSdu0", "hunter2"),
            Verdict::NoMatch
        );
    }

    #[test]
    fn sha256_crypt_default_credentials() {
        assert_eq!(
            verify(
                "$5$rounds=5000$saltstring$JZi6s3UTY7yQ.mIUS72QzgoEF8T6QbJoTOftn/Vm7c1",
                "default"
            ),
            Verdict::Match
        );
        assert_eq!(
            verify(
                "$5$abcsalt12$egUJtD7PERzbcgR/nWzHxBZDwbk7PoR9QXn31CaUcq/",
                "admin"
            ),
            Verdict::Match
        );
    }

    #[test]
    fn sha512_crypt_default_credentials() {
        assert_eq!(
            verify(
                "$6$rounds=5000$saltstring$6p43fZYI.QjsRRE84rwofulMnyqp504VY9sFYK14/NXu6XfSJmmWs.6LU23LEbtyE.wFHWhcL9ahBHbNgfPCc1",
                "default"
            ),
            Verdict::Match
        );
        assert_eq!(
            verify(
                "$6$abcsalt12$xVTHU6Ifw7m21v5IXNpEQM1G/HDajebt/qt8a3FrnxzBmgXWpecsAYQNalE3Oaotb83HDNkXt3gc4TbJMjplv1",
                "admin"
            ),
            Verdict::Match
        );
    }

    #[test]
    fn sha_crypt_non_default_does_not_match() {
        assert_eq!(
            verify(
                "$6$abcsalt12$xVTHU6Ifw7m21v5IXNpEQM1G/HDajebt/qt8a3FrnxzBmgXWpecsAYQNalE3Oaotb83HDNkXt3gc4TbJMjplv1",
                "hunter2"
            ),
            Verdict::NoMatch
        );
        assert_eq!(
            verify(
                "$5$abcXYZ12$tffhf423Gq6U4KVT21AMqiHanCKTGd8MYH4vGUIgO/1",
                "admin"
            ),
            Verdict::NoMatch
        );
    }

    #[test]
    fn locked_and_empty_accounts_are_not_applicable() {
        for stored in ["", "*", "!", "!!", "x", "  "] {
            assert_eq!(
                verify(stored, "admin"),
                Verdict::NotApplicable,
                "stored={stored:?}"
            );
        }
    }

    #[test]
    fn unsupported_schemes_fail_closed() {
        // Classic 13-char Unix DES-crypt (no `$` prefix) — deliberately
        // unsupported (see module docs).
        assert_eq!(verify("xOAFZqRz5RduI", "password"), Verdict::Unsupported);
        // bcrypt — a different login-hash ecosystem, not implemented.
        assert_eq!(
            verify(
                "$2y$05$bvIG6Nmid91Mu9RcmmWZfO5HJIMCT8riNW0hEp8f6/FuA2/mHZFpe",
                "password"
            ),
            Verdict::Unsupported
        );
        // Apache's MD5 variant shares the `$1$`-like shape but a different
        // salt magic; garbage/malformed text also fails closed.
        assert_eq!(
            verify("$apr1$abcdefgh$whatever", "default"),
            Verdict::Unsupported
        );
        assert_eq!(verify("not-a-hash-at-all", "default"), Verdict::Unsupported);
        // A `$1$` string with no trailing `$hash` field is malformed.
        assert_eq!(verify("$1$onlysalt", "default"), Verdict::Unsupported);
    }
}
