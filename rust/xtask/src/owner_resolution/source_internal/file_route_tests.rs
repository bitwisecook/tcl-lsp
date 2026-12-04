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

use super::*;

struct Fixture(PathBuf);
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn root() -> Fixture {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let sequence = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let directory = std::env::temp_dir().join(format!(
        "source-owner-fixture-{}-{sequence}",
        std::process::id()
    ));
    std::fs::create_dir(&directory).unwrap();
    std::fs::create_dir_all(directory.join("rust/a/src/shared")).unwrap();
    for (file, contents) in [
        ("Cargo.toml", "[package]\nname = \"a\"\n"),
        ("src/lib.rs", "mod shared;"),
        ("src/shared.rs", "mod owner; mod caller;"),
        ("src/shared/owner.rs", "pub(super) fn selected() {}"),
        (
            "src/shared/caller.rs",
            "fn consume() { super::owner::selected(); }",
        ),
    ] {
        std::fs::write(directory.join("rust/a").join(file), contents).unwrap();
    }
    Fixture(directory)
}
fn manifest() -> String {
    format!(
        "{START}\n| Surface | Owner source | Crate | Owner module | Entry | Visibility | Consumer source | Consumer module | Consumer entry | Route |\n| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |\n| source | `rust/a/src/shared/owner.rs` | `a` | `crate::shared::owner` | `selected` | pub(super) | `rust/a/src/shared/caller.rs` | `crate::shared::caller` | `consume` | `static` |\n{END}"
    )
}

#[test]
fn actual_file_routes_keep_exact_source_crate_module_and_consumer_identity() {
    let fixture = root();
    let (coverage, problems) = validate(&fixture.0, &manifest());
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(coverage.len(), 1);
    for changed in [
        manifest().replace("| `a` |", "| `other` |"),
        manifest().replace("crate::shared::owner", "crate::shared::other"),
        manifest().replace("rust/a/src/shared/owner.rs", "rust/a/src/shared/caller.rs"),
        manifest().replace("| `consume` |", "| `changed` |"),
        manifest().replace(
            "rust/a/src/shared/caller.rs",
            "rust/other/src/shared/caller.rs",
        ),
    ] {
        let (coverage, problems) = validate(&fixture.0, &changed);
        assert!(coverage.is_empty());
        assert_ne!(problems.len(), 0);
    }
}

#[test]
fn direct_self_module_routes_keep_the_existing_tree_bound_without_unrelated_loading() {
    let fixture = root();
    let source = "pub(super) struct Ledger; impl Ledger { pub(super) fn selected(&self) {} fn consume(&self) { self.selected(); } }";
    std::fs::write(fixture.0.join("rust/a/src/shared/owner.rs"), source).unwrap();
    let mut library = String::from("mod shared;\n");
    for index in 0..2050 {
        let module = format!("unrelated{index}");
        library.push_str("mod ");
        library.push_str(&module);
        library.push_str(";\n");
        std::fs::write(fixture.0.join(format!("rust/a/src/{module}.rs")), "").unwrap();
    }
    std::fs::write(fixture.0.join("rust/a/src/lib.rs"), library).unwrap();
    let mut rows = parse(&manifest()).unwrap();
    let row = rows.first_mut().unwrap();
    row.entry = "Ledger::selected".into();
    row.consumer_entry = "Ledger::consume".into();
    row.consumer_module = row.module.clone();
    row.consumer_source = row.source.clone();
    row.route = "self".into();
    let modules = CrateModules::load_for_route(&fixture.0, Path::new("rust/a"), row).unwrap();
    assert!(modules.check_row(row));
    assert!(modules.modules.len() < 2048);
    assert!(
        CrateModules::load(
            &fixture.0,
            Path::new("rust/a"),
            [&row.module, &row.consumer_module]
        )
        .is_err()
    );
    row.consumer_entry = "Other::consume".into();
    assert!(CrateModules::load_for_route(&fixture.0, Path::new("rust/a"), row).is_err());
}

#[test]
fn targeted_self_cache_cannot_lend_its_tree_to_full_receiver_routes() {
    let fixture = root();
    let mut library = String::from("mod shared;\n");
    for index in 0..2050 {
        let module = format!("unrelated{index}");
        library.push_str("mod ");
        library.push_str(&module);
        library.push_str(";\n");
        std::fs::write(fixture.0.join(format!("rust/a/src/{module}.rs")), "").unwrap();
    }
    std::fs::write(fixture.0.join("rust/a/src/lib.rs"), library).unwrap();
    std::fs::write(fixture.0.join("rust/a/src/shared/owner.rs"),
            "pub(super) struct Ledger; impl Ledger { pub(super) fn selected(&self) {} fn consume(&self) { self.selected(); } } fn borrow(ledger: &Ledger) { ledger.selected(); }").unwrap();
    let self_row = "| source | `rust/a/src/shared/owner.rs` | `a` | `crate::shared::owner` | `Ledger::selected` | pub(super) | `rust/a/src/shared/owner.rs` | `crate::shared::owner` | `Ledger::consume` | `self` |";
    let borrowed_row = self_row
        .replace("`Ledger::consume`", "`borrow`")
        .replace("`self`", "`parameter:ledger`");
    let text = format!("{START}\n{self_row}\n{borrowed_row}\n{END}");
    let (coverage, failures) = validate(&fixture.0, &text);
    assert_eq!(coverage.len(), 1);
    assert_eq!(failures.len(), 1);
    assert!(failures[0].contains("source module route exceeds bound"));

    // A separately loaded full mode keeps actual std shadow declarations.
    std::fs::write(fixture.0.join("rust/a/src/lib.rs"), "mod shared; mod std;").unwrap();
    std::fs::write(
        fixture.0.join("rust/a/src/std.rs"),
        "pub mod boxed { pub struct Box<T>(T); }",
    )
    .unwrap();
    std::fs::write(fixture.0.join("rust/a/src/shared/owner.rs"),
            "pub(super) struct Ledger; impl Ledger { pub(super) fn selected(&self) {} fn consume(&self) { self.selected(); } } fn borrow(ledger: &std::boxed::Box<Ledger>) { ledger.selected(); }").unwrap();
    let (coverage, failures) = validate(&fixture.0, &text);
    assert_eq!(coverage.len(), 1);
    assert_eq!(failures.len(), 1);
}

#[test]
fn explicit_binary_root_keeps_actual_child_modules_and_refuses_ambiguous_targets() {
    let fixture = root();
    std::fs::rename(
        fixture.0.join("rust/a/src/lib.rs"),
        fixture.0.join("rust/a/src/main.rs"),
    )
    .unwrap();
    let cargo = "[package]\nname = \"a\"\n[[bin]]\nname = \"a\"\npath = \"src/main.rs\"\n";
    std::fs::write(fixture.0.join("rust/a/Cargo.toml"), cargo).unwrap();
    let (coverage, failures) = validate(&fixture.0, &manifest());
    assert!(failures.is_empty(), "{failures:?}");
    assert_eq!(coverage.len(), 1);
    for changed in [
        cargo.replace("src/main.rs", "src/other.rs"),
        format!("{cargo}[[bin]]\nname = \"other\"\npath = \"src/main.rs\"\n"),
        format!("{cargo}[lib]\npath = \"src/custom.rs\"\n"),
    ] {
        std::fs::write(fixture.0.join("rust/a/Cargo.toml"), changed).unwrap();
        let (coverage, failures) = validate(&fixture.0, &manifest());
        assert!(coverage.is_empty());
        assert_ne!(failures.len(), 0);
    }
    std::fs::write(fixture.0.join("rust/a/Cargo.toml"), cargo).unwrap();
    std::fs::create_dir(fixture.0.join("rust/a/src/bin")).unwrap();
    assert_ne!(validate(&fixture.0, &manifest()).1.len(), 0);
}

#[test]
fn file_routes_refuse_path_overrides_conditionals_and_duplicate_modules() {
    for declaration in [
        "#[path = \"alternate.rs\"] mod owner; mod caller;",
        "#[cfg(test)] mod owner; mod caller;",
        "mod owner; mod owner; mod caller;",
        "mod owner { pub(super) fn selected() {} } mod caller;",
    ] {
        let fixture = root();
        std::fs::write(fixture.0.join("rust/a/src/shared.rs"), declaration).unwrap();
        let (coverage, problems) = validate(&fixture.0, &manifest());
        assert!(coverage.is_empty(), "{declaration}");
        assert!(!problems.is_empty(), "{declaration}");
    }
}

#[test]
fn registry_public_facade_private_kernel_keeps_real_self_and_static_bounds() {
    let fixture = root();
    std::fs::write(
            fixture.0.join("rust/a/src/shared/owner.rs"),
            "pub(super) struct Registry; impl Registry { pub(super) fn resolve(&self) { self.resolve_provider(); } fn resolve_provider(&self) { super::caller::build(); } }",
        ).unwrap();
    std::fs::write(
        fixture.0.join("rust/a/src/shared/caller.rs"),
        "pub(super) fn build() {}",
    )
    .unwrap();
    let mut library = String::from("mod shared;\n");
    for index in 0..2050 {
        let module = format!("unrelated{index}");
        library.push_str("mod ");
        library.push_str(&module);
        library.push_str(";\n");
        std::fs::write(fixture.0.join(format!("rust/a/src/{module}.rs")), "").unwrap();
    }
    std::fs::write(fixture.0.join("rust/a/src/lib.rs"), library).unwrap();
    let private_kernel = "| source | `rust/a/src/shared/owner.rs` | `a` | `crate::shared::owner` | `Registry::resolve_provider` | private | `rust/a/src/shared/owner.rs` | `crate::shared::owner` | `Registry::resolve` | `self` |";
    let internal_constructor = "| internal dependency | `rust/a/src/shared/caller.rs` | `a` | `crate::shared::caller` | `build` | pub(super) | `rust/a/src/shared/owner.rs` | `crate::shared::owner` | `Registry::resolve_provider` | `static` |";
    let text = format!("{START}\n{private_kernel}\n{internal_constructor}\n{END}");
    let (coverage, failures) = validate(&fixture.0, &text);
    assert_eq!(coverage.len(), 1);
    assert!(coverage.contains(&(
        "source".into(),
        "rust/a/src/shared/owner.rs".into(),
        "Registry::resolve_provider".into(),
    )));
    assert_eq!(failures.len(), 1);
    assert!(failures[0].contains("source module route exceeds bound"));
    assert!(failures[0].contains("internal dependency"));

    for changed in [
        private_kernel.replace("| private |", "| pub |"),
        private_kernel.replace("`Registry::resolve`", "`Other::resolve`"),
        private_kernel.replace("`Registry::resolve_provider`", "`Registry::absent`"),
    ] {
        let (coverage, failures) = validate(&fixture.0, &format!("{START}\n{changed}\n{END}"));
        assert!(coverage.is_empty());
        assert_ne!(failures.len(), 0);
    }
}

fn two_crates(
    owner_lib: &str,
    owner_files: &[(&str, &str)],
    consumer: &str,
    consumer_cargo: &str,
) -> Fixture {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let sequence = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let directory = std::env::temp_dir().join(format!(
        "source-owner-foreign-{}-{sequence}",
        std::process::id()
    ));
    std::fs::create_dir_all(directory.join("rust/b/src")).unwrap();
    std::fs::create_dir_all(directory.join("rust/a/src")).unwrap();
    std::fs::write(
        directory.join("rust/b/Cargo.toml"),
        "[package]\nname = \"b\"\n",
    )
    .unwrap();
    std::fs::write(directory.join("rust/b/src/lib.rs"), owner_lib).unwrap();
    for (file, contents) in owner_files {
        std::fs::write(directory.join("rust/b/src").join(file), contents).unwrap();
    }
    std::fs::write(directory.join("rust/a/Cargo.toml"), consumer_cargo).unwrap();
    std::fs::write(directory.join("rust/a/src/lib.rs"), "mod user;").unwrap();
    std::fs::write(directory.join("rust/a/src/user.rs"), consumer).unwrap();
    Fixture(directory)
}

const DEPENDS: &str = "[package]\nname = \"a\"\n\n[dependencies]\nb = { path = \"../b\" }\n";

fn foreign_manifest(
    owner_source: &str,
    owner_module: &str,
    entry: &str,
    visibility: &str,
    route: &str,
) -> String {
    format!(
        "{START}\n| Surface | Owner source | Crate | Owner module | Entry | Visibility | Consumer source | Consumer module | Consumer entry | Route |\n| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |\n| source | `{owner_source}` | `b` | `{owner_module}` | `{entry}` | {visibility} | `rust/a/src/user.rs` | `crate::user` | `consume` | `{route}` |\n{END}"
    )
}

#[test]
#[allow(clippy::too_many_lines)] // one table of accepted and rejected routes
fn foreign_static_routes_resolve_through_public_paths_only() {
    let direct = foreign_manifest("rust/b/src/util.rs", "crate::util", "tool", "pub", "static");
    let reexported = foreign_manifest(
        "rust/b/src/inner.rs",
        "crate::inner",
        "tool",
        "pub",
        "static",
    );
    let accepted = [
        (
            two_crates(
                "pub mod util;",
                &[("util.rs", "pub fn tool() {}")],
                "fn consume() { b::util::tool(); }",
                DEPENDS,
            ),
            &direct,
        ),
        (
            two_crates(
                "pub mod util;",
                &[("util.rs", "pub fn tool() {}")],
                "use b::util::tool; fn consume() { tool(); }",
                DEPENDS,
            ),
            &direct,
        ),
        (
            two_crates(
                "mod inner; pub use inner::tool;",
                &[("inner.rs", "pub fn tool() {}")],
                "fn consume() { b::tool(); }",
                DEPENDS,
            ),
            &reexported,
        ),
    ];
    for (fixture, manifest) in &accepted {
        let (coverage, problems) = validate(&fixture.0, manifest);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(coverage.len(), 1);
    }
    let crate_only = foreign_manifest(
        "rust/b/src/util.rs",
        "crate::util",
        "tool",
        "pub(crate)",
        "static",
    );
    let rejected = [
        (
            two_crates(
                "pub mod util;",
                &[("util.rs", "pub(crate) fn tool() {}")],
                "fn consume() { b::util::tool(); }",
                DEPENDS,
            ),
            &crate_only,
        ),
        (
            two_crates(
                "pub(crate) mod util;",
                &[("util.rs", "pub fn tool() {}")],
                "fn consume() { b::util::tool(); }",
                DEPENDS,
            ),
            &direct,
        ),
        (
            two_crates(
                "mod inner; pub(crate) use inner::tool;",
                &[("inner.rs", "pub fn tool() {}")],
                "fn consume() { b::tool(); }",
                DEPENDS,
            ),
            &reexported,
        ),
        (
            two_crates(
                "pub mod util;",
                &[("util.rs", "pub fn tool() {}")],
                "fn consume() { b::util::tool(); }",
                "[package]\nname = \"a\"\n",
            ),
            &direct,
        ),
        (
            two_crates(
                "pub mod util;",
                &[("util.rs", "pub fn tool() {}")],
                "fn consume() { b::util::tool(); }",
                "[package]\nname = \"a\"\n\n[dependencies]\nb = { path = \"../b\", package = \"c\" }\n",
            ),
            &direct,
        ),
        (
            two_crates(
                "pub mod util;",
                &[("util.rs", "pub fn tool() {}")],
                "fn consume() { b::util::other(); }",
                DEPENDS,
            ),
            &direct,
        ),
    ];
    for (fixture, manifest) in &rejected {
        let (coverage, problems) = validate(&fixture.0, manifest);
        assert!(coverage.is_empty(), "{manifest}");
        assert_ne!(problems.len(), 0);
    }
    let typed = foreign_manifest("rust/b/src/util.rs", "crate::util", "tool", "pub", "type");
    let fixture = two_crates(
        "pub mod util;",
        &[("util.rs", "pub fn tool() {}")],
        "fn consume() { b::util::tool(); }",
        DEPENDS,
    );
    let (coverage, problems) = validate(&fixture.0, &typed);
    assert!(coverage.is_empty());
    assert_ne!(problems.len(), 0);
}

const OWNER_EXPORTS: &str =
    "mod hidden; mod methods; pub use hidden::{issue, Envelope, Ledger as PublicLedger};";
const OWNER_FILES: &[(&str, &str)] = &[
    (
        "hidden.rs",
        "pub struct Ledger;
         pub struct Envelope { pub ledger: Ledger, pub(crate) secret: Ledger }
         pub fn issue() -> Envelope { Envelope { ledger: Ledger, secret: Ledger } }",
    ),
    (
        "methods.rs",
        "use crate::hidden::Ledger;
         impl Ledger {
             pub fn new() -> Option<Self> { Some(Self) }
             pub fn inspect(&self) {}
             pub(crate) fn internal(&self) {}
         }",
    ),
];

fn foreign_ledger_fixture(consumer: &str) -> Fixture {
    two_crates(OWNER_EXPORTS, OWNER_FILES, consumer, DEPENDS)
}

fn ledger_manifest(entry: &str, route: &str) -> String {
    let (file, module) = if entry == "Ledger" {
        ("rust/b/src/hidden.rs", "crate::hidden")
    } else {
        ("rust/b/src/methods.rs", "crate::methods")
    };
    foreign_manifest(file, module, entry, "pub", route)
}

#[test]
fn foreign_type_and_inherent_method_routes_use_public_reexports() {
    for (entry, route, consumer) in [
        (
            "Ledger",
            "type",
            "struct consume { ledger: b::PublicLedger }",
        ),
        (
            "Ledger",
            "signature-type",
            "use b::PublicLedger as Ledger; fn consume(_: Option<&Ledger>) {}",
        ),
        (
            "Ledger::inspect",
            "static",
            "use b::{self as api, PublicLedger as Ledger};
             fn consume(ledger: &Ledger) { api::PublicLedger::inspect(ledger); }",
        ),
        (
            "Ledger::inspect",
            "parameter:ledger",
            "use b::PublicLedger as Ledger;
             fn consume(ledger: &Ledger) { ledger.inspect(); }",
        ),
        (
            "Ledger::inspect",
            "producer:b::crate::hidden::Ledger::new",
            "fn consume() -> Option<()> {
                 let ledger = b::PublicLedger::new()?;
                 ledger.inspect(); Some(())
             }",
        ),
        (
            "Ledger::inspect",
            "producer-field:b::crate::hidden::issue:ledger",
            "fn consume() { b::issue().ledger.inspect(); }",
        ),
        (
            "Ledger::inspect",
            "parameter-field:value:ledger",
            "fn consume(value: &b::Envelope) { value.ledger.inspect(); }",
        ),
    ] {
        let fixture = foreign_ledger_fixture(consumer);
        let (coverage, errors) = validate(&fixture.0, &ledger_manifest(entry, route));
        assert!(errors.is_empty(), "{route}: {errors:?}");
        assert_eq!(coverage.len(), 1, "{route}");
    }
}

#[test]
fn foreign_method_routes_reject_unproven_producers_and_public_paths() {
    for (entry, route, consumer) in [
        (
            "Ledger::inspect",
            "static",
            "fn consume(ledger: &b::PublicLedger) { b::hidden::Ledger::inspect(ledger); }",
        ),
        (
            "Ledger::inspect",
            "static",
            "use b::PublicLedger::inspect;
             fn consume(ledger: &b::PublicLedger) { inspect(ledger); }",
        ),
        (
            "Ledger::inspect",
            "parameter:ledger",
            "use b::*; fn consume(ledger: &PublicLedger) { ledger.inspect(); }",
        ),
        (
            "Ledger::inspect",
            "parameter:ledger",
            "mod fake { pub mod b {
                 pub struct PublicLedger; impl PublicLedger { pub fn inspect(&self) {} }
             } }
             use fake::b::{self};
             fn consume(ledger: &b::PublicLedger) { ledger.inspect(); }",
        ),
        (
            "Ledger::internal",
            "parameter:ledger",
            "fn consume(ledger: &b::PublicLedger) { ledger.internal(); }",
        ),
        (
            "Ledger::inspect",
            "parameter-field:value:secret",
            "fn consume(value: &b::Envelope) { value.secret.inspect(); }",
        ),
        (
            "Ledger::inspect",
            "producer:b::crate::hidden::Ledger::new",
            "fn consume() -> Option<()> {
                 let make = b::PublicLedger::new;
                 make()?.inspect(); Some(())
             }",
        ),
        (
            "Ledger::inspect",
            "producer:b::crate::hidden::Ledger::new",
            "fn consume() { opaque!(b::PublicLedger::new()).inspect(); }",
        ),
        (
            "Ledger::inspect",
            "producer:b::crate::hidden::Ledger::new",
            "fn consume() -> Option<()> {
                 let mut ledger = b::PublicLedger::new()?;
                 ledger = unknown()?;
                 ledger.inspect(); Some(())
             }",
        ),
    ] {
        let fixture = foreign_ledger_fixture(consumer);
        let (coverage, errors) = validate(&fixture.0, &ledger_manifest(entry, route));
        assert!(coverage.is_empty(), "{consumer}");
        assert_eq!(errors.len(), 1, "{consumer}");
    }
}

#[test]
fn foreign_inherent_route_requires_the_exact_impl_file_and_dependency_path() {
    let consumer = "fn consume(ledger: &b::PublicLedger) { ledger.inspect(); }";
    let fixture = foreign_ledger_fixture(consumer);
    let wrong_file = foreign_manifest(
        "rust/b/src/hidden.rs",
        "crate::methods",
        "Ledger::inspect",
        "pub",
        "parameter:ledger",
    );
    let (coverage, errors) = validate(&fixture.0, &wrong_file);
    assert!(coverage.is_empty());
    assert_eq!(errors.len(), 1);

    let fixture = two_crates(
        OWNER_EXPORTS,
        OWNER_FILES,
        consumer,
        "[package]\nname = \"a\"\n[dependencies]\nb = { path = \"../other\" }\n",
    );
    let (coverage, errors) = validate(
        &fixture.0,
        &ledger_manifest("Ledger::inspect", "parameter:ledger"),
    );
    assert!(coverage.is_empty());
    assert_eq!(errors.len(), 1);
}

/// A crate that aliases another crate's generic IR type at its own receipts
/// (`type Tokens = ir::Tokens<Receipts>;`) reaches its binding records through
/// the facts slot, through a pure field-projection accessor, and through an
/// extension trait declared beside its implementation.
#[test]
fn binding_aliases_route_through_facts_slots_accessors_and_extension_traits() {
    let fixture = root();
    std::fs::create_dir_all(fixture.0.join("rust/ir/src")).unwrap();
    for (file, contents) in [
        ("rust/ir/Cargo.toml", "[package]\nname = \"ir\"\n"),
        (
            "rust/ir/src/lib.rs",
            "pub trait Facts { type Invocation; } pub struct Tokens<F: Facts> { pub facts: F::Invocation, pub words: u32 }",
        ),
        (
            "rust/a/Cargo.toml",
            "[package]\nname = \"a\"\n\n[dependencies]\nir = { path = \"../ir\" }\n",
        ),
        ("rust/a/src/lib.rs", "mod shared;"),
        ("rust/a/src/shared.rs", "mod owner; mod caller;"),
        (
            "rust/a/src/shared/owner.rs",
            "pub(super) struct Receipts; pub(super) struct Binding; pub(super) struct Record { pub(super) binding: Option<Binding> }
             impl Binding { pub(super) fn selected(&self) {} }
             impl ir::Facts for Receipts { type Invocation = Record; }
             pub(super) type Tokens = ir::Tokens<Receipts>;
             pub(super) trait TokensBinding { fn binding(&self) -> Option<&Binding>; fn chosen(&self); }
             impl TokensBinding for Tokens {
                 fn binding(&self) -> Option<&Binding> { self.facts.binding.as_ref() }
                 fn chosen(&self) {}
             }",
        ),
        (
            "rust/a/src/shared/caller.rs",
            "use super::owner::{Tokens, TokensBinding};
             fn direct(tokens: &Tokens) { if let Some(binding) = tokens.facts.binding.as_ref() { binding.selected(); } }
             fn accessed(tokens: &Tokens) -> Option<()> { tokens.binding()?.selected(); Some(()) }
             fn extended(tokens: &Tokens) { tokens.chosen(); }",
        ),
    ] {
        std::fs::write(fixture.0.join(file), contents).unwrap();
    }
    let row = |entry: &str, visibility: &str, consumer: &str, route: &str| {
        format!(
            "| source | `rust/a/src/shared/owner.rs` | `a` | `crate::shared::owner` | `{entry}` | {visibility} | `rust/a/src/shared/caller.rs` | `crate::shared::caller` | `{consumer}` | `{route}` |"
        )
    };
    let rows = [
        row(
            "Binding::selected",
            "pub(super)",
            "direct",
            "parameter-field:tokens:binding",
        ),
        row(
            "Binding::selected",
            "pub(super)",
            "accessed",
            "parameter-field:tokens:binding",
        ),
        row(
            "Tokens::chosen",
            "pub(super)",
            "extended",
            "parameter:tokens",
        ),
    ];
    let text = format!("{START}\n{}\n{END}", rows.join("\n"));
    let (coverage, problems) = validate(&fixture.0, &text);
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(coverage.len(), 2);

    // The facts slot adds no hop, so it is not a route of its own.
    let slot_hop = row(
        "Binding::selected",
        "pub(super)",
        "direct",
        "parameter-field:tokens:facts.binding",
    );
    let (_, problems) = validate(&fixture.0, &format!("{START}\n{slot_hop}\n{END}"));
    assert_eq!(problems.len(), 1);

    // Without the dependency, the alias names nothing this crate can follow.
    std::fs::write(
        fixture.0.join("rust/a/Cargo.toml"),
        "[package]\nname = \"a\"\n",
    )
    .unwrap();
    let (coverage, problems) = validate(&fixture.0, &text);
    assert_eq!(coverage.len(), 1, "only the extension-trait row survives");
    assert_eq!(problems.len(), 2, "{problems:?}");

    computing_accessors_carry_no_route(&fixture, row);
}

fn computing_accessors_carry_no_route(
    fixture: &Fixture,
    row: impl Fn(&str, &str, &str, &str) -> String,
) {
    std::fs::write(
        fixture.0.join("rust/a/Cargo.toml"),
        "[package]\nname = \"a\"\n\n[dependencies]\nir = { path = \"../ir\" }\n",
    )
    .unwrap();
    let owner = std::fs::read_to_string(fixture.0.join("rust/a/src/shared/owner.rs")).unwrap();
    std::fs::write(
        fixture.0.join("rust/a/src/shared/owner.rs"),
        owner.replace(
            "{ self.facts.binding.as_ref() }",
            "{ self.facts.binding.as_ref().filter(|_| self.words > 0) }",
        ),
    )
    .unwrap();
    let accessed = row(
        "Binding::selected",
        "pub(super)",
        "accessed",
        "parameter-field:tokens:binding",
    );
    let (_, problems) = validate(&fixture.0, &format!("{START}\n{accessed}\n{END}"));
    assert_eq!(problems.len(), 1);
}

/// A crate's extension trait for another crate's public type, imported by a
/// `use` beside it, declares owner methods with the trait's visibility; the
/// imported type must be public in its own crate.
#[test]
fn extension_traits_route_for_imported_types_of_path_dependencies() {
    let fixture = root();
    std::fs::create_dir_all(fixture.0.join("rust/b/src")).unwrap();
    for (file, contents) in [
        ("rust/b/Cargo.toml", "[package]\nname = \"b\"\n"),
        (
            "rust/b/src/lib.rs",
            "pub mod frames; mod hidden;",
        ),
        ("rust/b/src/frames.rs", "pub struct Frame;"),
        ("rust/b/src/hidden.rs", "pub struct Secret;"),
        (
            "rust/a/Cargo.toml",
            "[package]\nname = \"a\"\n\n[dependencies]\nb = { path = \"../b\" }\n",
        ),
        ("rust/a/src/lib.rs", "mod shared;"),
        ("rust/a/src/shared.rs", "mod owner; mod caller;"),
        (
            "rust/a/src/shared/owner.rs",
            "use b::frames::Frame;
             pub(super) trait FrameBody { fn body(&self); }
             impl FrameBody for Frame { fn body(&self) {} }",
        ),
        (
            "rust/a/src/shared/caller.rs",
            "use super::owner::FrameBody;
             fn consume(frame: &b::frames::Frame) { frame.body(); }",
        ),
    ] {
        std::fs::write(fixture.0.join(file), contents).unwrap();
    }
    let text = format!(
        "{START}\n| source | `rust/a/src/shared/owner.rs` | `a` | `crate::shared::owner` | `Frame::body` | pub(super) | `rust/a/src/shared/caller.rs` | `crate::shared::caller` | `consume` | `parameter:frame` |\n{END}"
    );
    let (coverage, problems) = validate(&fixture.0, &text);
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(coverage.len(), 1);

    // A type private to its own crate cannot carry the trait's owner methods.
    let owner = "rust/a/src/shared/owner.rs";
    std::fs::write(
        fixture.0.join(owner),
        "use b::hidden::Secret as Frame;
         pub(super) trait FrameBody { fn body(&self); }
         impl FrameBody for Frame { fn body(&self) {} }",
    )
    .unwrap();
    let (coverage, problems) = validate(&fixture.0, &text);
    assert!(coverage.is_empty());
    assert_eq!(problems.len(), 1, "{problems:?}");
}
