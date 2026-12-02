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

use tcl_registry::{CommandSpec, model::tcllib_module};

fn tcllib_modules() -> Vec<&'static tcl_registry::model::TcllibModule> {
    tcl_catalogue::SHIPPED
        .iter()
        .filter_map(|surface| surface.hooks.library)
        .collect()
}

fn tcllib_command_specs() -> Vec<&'static CommandSpec> {
    tcl_catalogue::SHIPPED
        .iter()
        .filter(|surface| surface.hooks.library.is_some())
        .flat_map(|surface| surface.specs().iter().copied())
        .collect()
}

use tcl_dialect::model::{Family, SpecSurface, SurfaceQuery, surface_admits};

#[test]
fn every_tcllib_spec_has_required_package() {
    tcl_catalogue::install().unwrap();
    // Every package owns the rows it installs and gates those rows on itself.
    let mut seen = std::collections::HashSet::new();
    for surface in tcl_catalogue::SHIPPED {
        let Some(module) = surface.hooks.library else {
            continue;
        };
        assert!(!surface.specs().is_empty(), "{}", module.package);
        for spec in surface.specs() {
            assert_eq!(spec.required_package, Some(module.package), "{}", spec.name);
            assert!(seen.insert((module.package, spec.name)), "{}", spec.name);
        }
    }
}

#[test]
fn required_package_matches_provider() {
    tcl_catalogue::install().unwrap();
    let specs = tcllib_command_specs();
    let pkg = |name: &str| {
        specs
            .iter()
            .find(|s| s.name == name)
            .and_then(|s| s.required_package)
    };
    // Flat namespace → leading segment.
    assert_eq!(pkg("csv::split"), Some("csv"));
    assert_eq!(pkg("base64::decode"), Some("base64"));
    assert_eq!(pkg("uuid::uuid"), Some("uuid"));
    // Two-level namespace.
    assert_eq!(pkg("math::statistics::mean"), Some("math::statistics"));
    // `struct::*` ensembles own their package name.
    assert_eq!(pkg("struct::list"), Some("struct::list"));
    assert_eq!(pkg("struct::queue"), Some("struct::queue"));
    // Versioned sha packages. `::sha2` is the *namespace*; the
    // package `tmp/tcllib-2.0/modules/sha1/sha256.tcl` provides is
    // `sha256`, and that is what a user writes.
    assert_eq!(pkg("sha1::sha1"), Some("sha1"));
    assert_eq!(pkg("sha2::sha256"), Some("sha256"));
    for name in [
        "bench::out::csv",
        "bench::out::text",
        "fileutil::magic::filetype",
        "grammar::me::cpu",
        "page::util::flow",
        "page::util::norm::lemon",
        "page::util::norm::peg",
        "pt::rde",
        "tcl::chan::core",
        "tcl::chan::events",
        "tcl::transform::core",
    ] {
        assert_eq!(pkg(name), Some(name));
    }
    assert_eq!(pkg("tcl::combine"), Some("tcl::randomseed"));
    assert!(
        !specs
            .iter()
            .any(|spec| matches!(spec.name, "export" | "import"))
    );
}

/// Every catalogue package is backed by the tcllib 2.0 inventory.
#[test]
fn the_identity_census_is_closed() {
    tcl_catalogue::install().unwrap();
    let mut unknown: Vec<&str> = tcllib_command_specs()
        .iter()
        .filter_map(|spec| spec.owning_package())
        .filter(|package| tcllib_module(package).is_none())
        .collect();
    unknown.sort_unstable();
    unknown.dedup();
    assert!(
        unknown.is_empty(),
        "tcllib packages absent from the module table: {unknown:?}"
    );
}

/// Every row of the module table is a name the catalogue actually
/// uses — the census closes in both directions, so a module drifts
/// out of the table when its last command leaves the catalogue.
///
/// `oo::util` is the one row provided from outside this module: its
/// three commands (`link`, `mymethod`, `classvariable`) are `TclOO`
/// helpers filed under `commands::tcl`, because the same names have a
/// core 9.0 route beside the tcllib one.
#[test]
fn the_module_table_carries_no_unused_rows() {
    tcl_catalogue::install().unwrap();
    let mut used: std::collections::HashSet<&str> = tcllib_command_specs()
        .iter()
        .filter_map(|spec| spec.owning_package())
        .collect();
    used.insert("oo::util");
    let unused: Vec<&str> = tcllib_modules()
        .into_iter()
        .map(|module| module.package)
        .filter(|package| !used.contains(package))
        .collect();
    assert!(unused.is_empty(), "unused module rows: {unused:?}");
}

/// The Tcl-core floor is now read per module from the sources, so it
/// covers the whole distribution rather than the two names an
/// ordinary `match` would happen to list.
#[test]
fn tcl85_plus_packages_are_gated_out_of_tcl84() {
    tcl_catalogue::install().unwrap();
    let specs = tcllib_command_specs();
    for spec in &specs {
        let Some(package) = spec.owning_package() else {
            continue;
        };
        let rows = spec.surface.expect("tcllib command carries a surface");
        let Some(floor) = tcllib_module(package).and_then(|module| module.core_floor) else {
            continue;
        };
        assert!(
            !surface_admits(rows, Some(&SurfaceQuery::core(Family::Tcl, "8.4"))) || floor == "8.4",
            "`{}` (package {package}) must not be offered below its declared Tcl floor",
            spec.name,
        );
        // Tcl 9.0 provides the oo::util helpers in TclOO itself.
        let release = if package == "oo::util" { "8.6" } else { "9.0" };
        assert!(
            surface_admits(rows, Some(&SurfaceQuery::core(Family::Tcl, release))),
            "`{}` should be available under Tcl {release}",
            spec.name,
        );
    }
    // The two names the old hand-written table carried still hold …
    let gated: Vec<_> = specs
        .iter()
        .filter(|s| s.name.starts_with("report::") || s.name.starts_with("stooop::"))
        .collect();
    assert!(!gated.is_empty(), "expected report::/stooop:: commands");
    for spec in gated {
        let rows = spec.surface.expect("a tcllib command carries a surface");
        let at = |release| surface_admits(rows, Some(&SurfaceQuery::core(Family::Tcl, release)));
        assert!(!at("8.4"), "{}", spec.name);
        assert!(at("8.6"), "{}", spec.name);
    }
    // … and so do the ones it silently missed: `csv` carries the same
    // `8.5 9` guard, and the 8.6-floor modules lose 8.5 as well.
    let admits = |rows: &[SpecSurface], release: &str| {
        surface_admits(rows, Some(&SurfaceQuery::core(Family::Tcl, release)))
    };
    let floor_of = |name: &str| {
        specs
            .iter()
            .find(|s| s.name == name)
            .and_then(|s| s.surface)
            .expect("spec")
    };
    assert!(!admits(floor_of("csv::split"), "8.4"));
    assert!(admits(floor_of("csv::split"), "8.5"));
    assert!(!admits(floor_of("defer::defer"), "8.5"));
    assert!(admits(floor_of("defer::defer"), "8.6"));
}

#[test]
fn default_registry_carries_tcllib_required_package() {
    tcl_catalogue::install().unwrap();
    // The package survives into the built registry so the
    // analyser's W120 emitter can read it.
    let reg = tcl_registry::registry::CommandRegistry::build_default();
    assert_eq!(
        reg.get("csv::split").and_then(|s| s.required_package),
        Some("csv"),
    );
}

#[test]
fn crypto_encoding_packages_are_registered_with_their_package() {
    tcl_catalogue::install().unwrap();
    // The crypto / hash / checksum / encoding cluster carries the *provider*
    // package, which frequently differs from the leading namespace segment.
    let specs = tcllib_command_specs();
    let pkg = |name: &str| {
        specs
            .iter()
            .find(|s| s.name == name)
            .and_then(|s| s.required_package)
    };
    // Namespace segment == package.
    assert_eq!(pkg("md4::md4"), Some("md4"));
    assert_eq!(pkg("md4::hmac"), Some("md4"));
    assert_eq!(pkg("md5crypt::md5crypt"), Some("md5crypt"));
    assert_eq!(pkg("aes::aes"), Some("aes"));
    assert_eq!(pkg("blowfish::blowfish"), Some("blowfish"));
    assert_eq!(pkg("rc4::rc4"), Some("rc4"));
    assert_eq!(pkg("otp::otp-md5"), Some("otp"));
    // Namespace segment != package.
    assert_eq!(pkg("ripemd::ripemd128"), Some("ripemd128"));
    assert_eq!(pkg("ripemd::ripemd160"), Some("ripemd160"));
    assert_eq!(pkg("crc::crc16"), Some("crc16"));
    assert_eq!(pkg("crc::crc32"), Some("crc32"));
    assert_eq!(pkg("crc::cksum"), Some("cksum"));
    assert_eq!(pkg("crc::sum"), Some("sum"));
    assert_eq!(pkg("DES::des"), Some("des"));
    assert_eq!(pkg("base32::encode"), Some("base32"));
    assert_eq!(pkg("base32::hex::encode"), Some("base32::hex"));
    // The 18-variant crc16 family is fully present.
    assert_eq!(pkg("crc::crc-ccitt"), Some("crc16"));
    assert_eq!(pkg("crc::xmodem"), Some("crc16"));
    assert_eq!(pkg("crc::modbus"), Some("crc16"));
    // Binary-encoding and text packages.
    assert_eq!(pkg("ascii85::encode"), Some("ascii85"));
    assert_eq!(pkg("uuencode::uuencode"), Some("uuencode"));
    assert_eq!(pkg("yencode::ydecode"), Some("yencode"));
    assert_eq!(pkg("soundex::knuth"), Some("soundex"));
    assert_eq!(pkg("stringprep::compare"), Some("stringprep"));
    assert_eq!(pkg("unicode::normalize"), Some("unicode"));
    // Data / utility packages (namespace != package for inifile).
    assert_eq!(pkg("ini::open"), Some("inifile"));
    assert_eq!(pkg("ini::commentchar"), Some("inifile"));
    assert_eq!(pkg("units::convert"), Some("units"));
    assert_eq!(pkg("counter::start"), Some("counter"));
    // math core packages (each math sub-namespace is its own package).
    assert_eq!(pkg("math::mean"), Some("math"));
    assert_eq!(pkg("math::random"), Some("math"));
    assert_eq!(pkg("math::fuzzy::teq"), Some("math::fuzzy"));
    assert_eq!(pkg("math::roman::toroman"), Some("math::roman"));
    assert_eq!(pkg("math::constants::constants"), Some("math::constants"));
    // Functional / scoping packages.
    assert_eq!(pkg("lambda"), Some("lambda"));
    assert_eq!(pkg("defer::defer"), Some("defer"));
    assert_eq!(pkg("tie::tie"), Some("tie"));
    assert_eq!(pkg("base32::core::define"), Some("base32::core"));
    // Web / protocol packages.
    assert_eq!(pkg("asn::asnInteger"), Some("asn"));
    assert_eq!(pkg("asn::asnGetSequence"), Some("asn"));
    assert_eq!(pkg("ncgi::parse"), Some("ncgi"));
    assert_eq!(pkg("htmlparse::parse"), Some("htmlparse"));
    // Ensemble + flat packages from the later batches.
    assert_eq!(pkg("generator"), Some("generator"));
    assert_eq!(pkg("debug"), Some("debug"));
    assert_eq!(pkg("hook"), Some("hook"));
    assert_eq!(pkg("websocket::open"), Some("websocket"));
}

#[test]
fn generator_ensemble_has_subcommands() {
    tcl_catalogue::install().unwrap();
    // `generator` dispatches on a sub-command word (define/yield/foreach/…).
    let specs = tcllib_command_specs();
    let gen_cmd = specs
        .iter()
        .find(|s| s.name == "generator")
        .expect("generator registered");
    let names: Vec<&str> = gen_cmd.subcommands.iter().map(|s| s.name).collect();
    assert!(
        names.contains(&"define"),
        "generator has a define subcommand"
    );
    assert!(names.contains(&"yield"), "generator has a yield subcommand");
    assert!(
        gen_cmd.subcommands.len() > 20,
        "generator has many subcommands"
    );
}

#[test]
fn lambda_body_and_param_roles_recurse() {
    tcl_catalogue::install().unwrap();
    // `lambda arguments body` — the argument list is a param list and the
    // body is a Tcl script, so both drive semantic-token recursion like a
    // bare `proc` / `apply`.
    use tcl_registry::ArgRole;
    let reg = tcl_registry::registry::CommandRegistry::build_default();
    let args = ["{x y}", "{return [expr {$x + $y}]}"];
    let bodies = reg.arg_indices_for_role("lambda", &args, ArgRole::Body);
    let params = reg.arg_indices_for_role("lambda", &args, ArgRole::ParamList);
    assert_eq!(bodies, vec![1], "lambda body index");
    assert_eq!(params, vec![0], "lambda param-list index");
}

#[test]
fn unicode_normalize_form_is_a_closed_enum() {
    tcl_catalogue::install().unwrap();
    // `unicode::normalize form uclist` — the form word is a closed set
    // (D / C / KD / KC) so an out-of-set literal is flagged (W127).
    let reg = tcl_registry::registry::CommandRegistry::build_default();
    let spec = reg.get("unicode::normalize").expect("registered");
    let forms: Vec<&str> = spec
        .arg_values
        .iter()
        .find(|(i, _)| *i == 0)
        .map_or_default(|(_, vs)| vs.iter().map(|v| v.value).collect());
    assert_eq!(forms, ["D", "C", "KD", "KC"]);
    assert!(spec.closed_value_args.contains(&0), "form arg is closed");
}

#[test]
fn cipher_mode_and_dir_options_are_enumerated() {
    tcl_catalogue::install().unwrap();
    // The block-cipher primary commands expose closed enum option values
    // (`-mode`, `-dir`) so completion / validation can drive them.
    let reg = tcl_registry::registry::CommandRegistry::build_default();
    let des = reg.get("DES::des").expect("DES::des registered");
    let mode = des
        .options
        .iter()
        .find(|o| o.name == "-mode")
        .expect("DES::des has -mode");
    let modes: Vec<&str> = mode.value_values().iter().map(|v| v.value).collect();
    assert!(mode.value_is_closed(), "-mode set is closed");
    assert_eq!(modes, ["ecb", "cbc", "cfb", "ofb"]);
}

#[test]
fn control_package_maps_to_control() {
    tcl_catalogue::install().unwrap();
    // The `control` module's control-flow commands are gated on the
    // `control` package.
    let specs = tcllib_command_specs();
    let names = [
        "control::do",
        "control::assert",
        "control::control",
        "control::no-op",
    ];
    for name in names {
        let spec = specs.iter().find(|s| s.name == name);
        assert_eq!(
            spec.and_then(|s| s.required_package),
            Some("control"),
            "missing/incorrect required_package for `{name}`",
        );
    }
}

#[test]
fn control_do_recurses_body_expr_and_keyword() {
    tcl_catalogue::install().unwrap();
    // `control::do body ?option test?` — the body is a script, the
    // option word (`while`/`until`) is a keyword, and the test is an
    // expression.  These roles drive semantic-token recursion.
    use tcl_registry::ArgRole;
    let reg = tcl_registry::registry::CommandRegistry::build_default();
    let args = ["{body}", "while", "{$x < 10}"];
    let bodies = reg.arg_indices_for_role("control::do", &args, ArgRole::Body);
    let keywords = reg.arg_indices_for_role("control::do", &args, ArgRole::Keyword);
    let exprs = reg.arg_indices_for_role("control::do", &args, ArgRole::Expr);
    assert_eq!(bodies, vec![0], "body role");
    assert_eq!(keywords, vec![1], "keyword role");
    assert_eq!(exprs, vec![2], "expr role");
}

#[test]
fn control_do_option_roles_only_apply_to_full_form() {
    tcl_catalogue::install().unwrap();
    // `?option test?` is only meaningful as a complete pair — a lone
    // `option` (the malformed two-word form) must NOT be highlighted as
    // a keyword just because it sits at that position.
    use tcl_registry::ArgRole;
    let reg = tcl_registry::registry::CommandRegistry::build_default();
    // body-only form: just the body recurses, no keyword/expr.
    let one = ["{body}"];
    assert_eq!(
        reg.arg_indices_for_role("control::do", &one, ArgRole::Body),
        vec![0],
    );
    assert_eq!(
        reg.arg_indices_for_role("control::do", &one, ArgRole::Keyword)
            .len(),
        0,
    );
    // malformed two-word form (`body` + lone option): no keyword role.
    let two = ["{body}", "while"];
    assert!(
        reg.arg_indices_for_role("control::do", &two, ArgRole::Keyword)
            .is_empty(),
        "lone option word must not be a keyword",
    );
    assert_eq!(
        reg.arg_indices_for_role("control::do", &two, ArgRole::Expr)
            .len(),
        0,
    );
}

#[test]
fn control_assert_recurses_expr() {
    tcl_catalogue::install().unwrap();
    use tcl_registry::ArgRole;
    let reg = tcl_registry::registry::CommandRegistry::build_default();
    let args = ["{$x == 10}", "msg"];
    let exprs = reg.arg_indices_for_role("control::assert", &args, ArgRole::Expr);
    assert_eq!(exprs, vec![0], "control::assert expr role");
}

#[test]
fn struct_list_foreachperm_recurses_body() {
    tcl_catalogue::install().unwrap();
    // `struct::list foreachperm var sequence body` — subcommand-level
    // body/var roles (indices are +1 for the subcommand word).
    use tcl_registry::ArgRole;
    let reg = tcl_registry::registry::CommandRegistry::build_default();
    let args = ["foreachperm", "p", "{a b c}", "{body}"];
    let bodies = reg.arg_indices_for_role("struct::list", &args, ArgRole::Body);
    let writes = reg.arg_indices_for_role("struct::list", &args, ArgRole::VarWrite);
    assert_eq!(bodies, vec![3], "foreachperm body index");
    assert_eq!(writes, vec![1], "foreachperm var index");
}

#[test]
fn struct_list_mapfor_is_body_filterfor_is_expr() {
    tcl_catalogue::install().unwrap();
    // `mapfor`'s third argument is a Tcl script (body); `filterfor`'s
    // is an expression — they must not be conflated.
    use tcl_registry::ArgRole;
    let reg = tcl_registry::registry::CommandRegistry::build_default();
    let mapfor = ["mapfor", "x", "{1 2 3}", "{body}"];
    let filterfor = ["filterfor", "x", "{1 2 3}", "{$x > 1}"];
    assert_eq!(
        reg.arg_indices_for_role("struct::list", &mapfor, ArgRole::Body),
        vec![3],
        "mapfor script is a body",
    );
    assert!(
        reg.arg_indices_for_role("struct::list", &mapfor, ArgRole::Expr)
            .is_empty(),
        "mapfor script is not an expr",
    );
    assert_eq!(
        reg.arg_indices_for_role("struct::list", &filterfor, ArgRole::Expr),
        vec![3],
        "filterfor cond is an expr",
    );
}

use tcl_dialect::model::Version;
use tcl_registry::model::module_version_set;

fn v(text: &str) -> Version {
    Version::parse(text).expect("test version")
}

#[test]
fn every_package_has_exactly_one_surface() {
    tcl_catalogue::install().unwrap();
    let mut modules = tcllib_modules();
    modules.sort_unstable_by_key(|module| module.package);
    for pair in modules.windows(2) {
        assert!(
            pair[0].package < pair[1].package,
            "`{}` must sort before `{}` (binary search)",
            pair[0].package,
            pair[1].package,
        );
    }
}

#[test]
fn every_row_is_well_formed() {
    tcl_catalogue::install().unwrap();
    for module in tcllib_modules() {
        assert!(!module.trains.is_empty(), "{}", module.package);
        assert!(!module.evidence.is_empty(), "{}", module.package);
        let set = module_version_set(module.package)
            .unwrap_or_else(|| panic!("{} has a version set", module.package));
        assert_eq!(&VersionAxisId::package(module.package), set.axis());
        assert!(!set.is_empty(), "{}", module.package);
        for train in module.trains {
            assert!(
                set.contains(&v(train)),
                "{} must admit its own train {train}",
                module.package,
            );
        }
        if let Some(floor) = module.core_floor {
            assert!(
                matches!(floor, "8.4" | "8.5" | "8.6" | "9.0" | "9.1"),
                "{}: `{floor}` is not a ladder release",
                module.package,
            );
        }
    }
}

/// A train is a *requirement*, so a module's applicability is a range
/// — never the single point its `pkgIndex.tcl` happens to ship, stated
/// here as an invariant over the whole table.
#[test]
fn a_single_train_is_still_a_range() {
    tcl_catalogue::install().unwrap();
    let csv = module_version_set("csv").expect("csv");
    assert!(csv.contains(&v("0.10")));
    assert!(csv.contains(&v("0.99")), "the whole 0.x line, not a point");
    assert!(!csv.contains(&v("1.0")), "the next major is a new train");
    assert!(!csv.contains(&v("0.9.9")), "below the shipped version");
}

/// The parallel-train modules: two disjoint ranges, not one span.
#[test]
fn parallel_trains_stay_disjoint_ranges() {
    tcl_catalogue::install().unwrap();
    for (package, old, new, between) in [
        ("md5", "1.4.6", "2.0.9", "1.9.0"),
        ("sha1", "1.1.2", "2.0.5", "1.5"),
        ("snit", "1.4.3", "2.3.4", "1.9"),
        ("struct::tree", "1.2.3", "2.1.3", "1.9"),
        ("struct::graph", "1.2.2", "2.4.4", "1.9"),
    ] {
        let set = module_version_set(package).expect(package);
        assert_eq!(set.ranges().len(), 2, "{package} has two trains");
        assert!(set.contains(&v(old)), "{package} {old}");
        assert!(set.contains(&v(new)), "{package} {new}");
        assert!(set.contains(&v(between)), "{package} {between} (1.x line)");
        assert!(!set.contains(&v("0.9")), "{package} below both trains");
    }
    // …and the gap between the 1.x line's top and the 2.x train's
    // start is genuinely outside the set.
    let tree = module_version_set("struct::tree").expect("struct::tree");
    assert!(!tree.contains(&v("2.0")), "2.0 predates the 2.1.3 train");
}

/// Package identity is the `package require` spelling, not the module
/// directory and not the command namespace — the two rows that make
/// the distinction load-bearing.
#[test]
fn identity_is_the_require_spelling_not_the_directory() {
    tcl_catalogue::install().unwrap();
    assert!(tcllib_module("oo::util").is_some());
    assert!(tcllib_module("ooutil").is_none(), "the directory name");
    assert!(tcllib_module("sha256").is_some());
    assert!(tcllib_module("sha2").is_none(), "the ::sha2 namespace");
    assert_eq!(
        tcllib_module("sha256").map(|m| m.evidence),
        Some("sha1/pkgIndex.tcl")
    );
}

/// Every module sits on **its own** axis, so no two modules' sets are
/// comparable (invariant I2) and none of them is the core axis.
#[test]
fn each_module_owns_its_axis() {
    tcl_catalogue::install().unwrap();
    let tree = module_version_set("struct::tree").expect("struct::tree");
    let list = module_version_set("struct::list").expect("struct::list");
    assert!(
        tree.intersect(&list).is_err(),
        "different package axes must refuse comparison (I2)"
    );
    let core = VersionAxisId::core(tcl_dialect::model::Family::Tcl);
    for module in tcllib_modules() {
        assert_ne!(
            &core,
            module_version_set(module.package)
                .expect(module.package)
                .axis(),
            "{} must not sit on the core axis",
            module.package,
        );
    }
}

/// A tcllib module is **hosted**, never ambient. No compiled environment ships one as
/// part of its runtime, so none is closed-world and none is
/// placement-gated — its commands stay leniently visible with W120
/// owning the nag, and its floor comes from `package require`.
#[test]
fn hosted_modules_are_never_ambient() {
    tcl_catalogue::install().unwrap();
    for module in tcllib_modules() {
        assert!(
            !tcl_registry::model::surface::is_placement_gated_package(module.package),
            "{} must not be placement-gated (it is hosted, not ambient)",
            module.package,
        );
        assert!(
            !tcl_registry::model::surface::is_closed_world_package(module.package),
            "{} must not be a closed-world vendor runtime",
            module.package,
        );
    }
}

use tcl_dialect::model::VersionAxisId;
use tcl_registry::model::PackageId;
use tcl_registry::model::surface::{Provider, declarations_for_spec};

/// A tcllib module's package row is applicable over the
/// module's own **trains**, not over the whole axis: the version
/// range is a property of the declaration, on the module's own axis,
/// and a parallel-train module contributes two disjoint ranges.
#[test]
fn a_tcllib_module_row_carries_its_declared_trains() {
    tcl_catalogue::install().unwrap();
    let row_for = |package: &'static str| {
        let spec = CommandSpec {
            name: "surface-test",
            surface: Some(SpecSurface::ALL_TCL),
            required_package: Some(package),
            tcllib_package: Some(package),
            ..CommandSpec::DEFAULT
        };
        declarations_for_spec(&spec)
            .into_iter()
            .find(|row| row.provider == Provider::Package(PackageId::new(package)))
            .expect("a package row")
    };
    // Single train: the whole major line, never the shipped point.
    let csv = row_for("csv");
    assert_eq!(csv.applicable.axis(), &VersionAxisId::package("csv"));
    assert_eq!(csv.applicable.ranges().len(), 1);
    assert!(csv.applicable.contains(&v("0.10")));
    assert!(!csv.applicable.contains(&v("1.0")));
    // Parallel trains: two disjoint ranges on one axis.
    let tree = row_for("struct::tree");
    assert_eq!(tree.applicable.ranges().len(), 2);
    assert!(tree.applicable.contains(&v("1.2.3")));
    assert!(tree.applicable.contains(&v("2.1.3")));
    assert!(!tree.applicable.contains(&v("2.0")));
    // A package the census does not carry keeps the full-axis
    // fallback — the model has no per-version evidence for it.
    let http = row_for("http");
    assert!(http.applicable.contains(&v("0.1")));
    assert!(http.applicable.contains(&v("99.0")));
}
