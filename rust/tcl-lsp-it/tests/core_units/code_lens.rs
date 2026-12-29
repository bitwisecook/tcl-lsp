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

use tcl_diagnostics::analyser::{Analyser, AnalysisResult};
use tcl_ide_edit::original_member_rename::original_member_occurrence_census;
use tcl_ide_nav::code_lens::{
    CodeLens, code_lenses, lens_qname_exists, logical_lens_reference_advice, logical_source_lenses,
};
use tcl_ide_nav::references::ReadonlyReferenceCoverage;
use tcl_lexer::LineIndex;

fn analyse(source: &str) -> AnalysisResult {
    let mut a = Analyser::new();
    a.analyse(source, "tcl8.6").clone()
}

fn source_currency_analysis(
    source: &str,
    environment: &str,
    registry: std::sync::Arc<tcl_registry::CommandRegistry>,
) -> AnalysisResult {
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let input = tcl_model::input::ResolvedAnalysisInput::new(
        profile,
        profile,
        std::sync::Arc::new(
            tcl_registry::model::ingress::resolve_environment(environment)
                .default_context_registry()
                .with_command_store(registry),
        ),
        tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
    );
    let analysis = Analyser::new()
        .with_resolved_input(input)
        .analyse(source, profile.name);
    assert!(analysis.allows_lexical_declaration_advice());
    analysis
}

#[test]
fn original_logical_lenses_keep_complete_source_currency_and_actual_profile() {
    super::install_surfaces();
    // naming.consumer.original-code-lens
    // docs/design/analysis/name-resolution-proofs/original-code-lens.md
    let source = "proc p {} {p}; p";
    let registry = std::sync::Arc::new(tcl_registry::CommandRegistry::build_default());
    let lenses = |text: &str, analysis: &AnalysisResult| {
        code_lenses(
            text,
            Some(analysis),
            None,
            "file:///source.tcl",
            Some(original_member_occurrence_census),
        )
    };
    for environment in ["tcl8.4", "tcl8.6"] {
        let analysis = source_currency_analysis(source, environment, registry.clone());
        let current = lenses(source, &analysis);
        assert_eq!(current.len(), 1);
        assert_eq!(current[0].qname, "::p");
        assert_eq!(lenses("proc q {} {q}; q", &analysis), [] as [CodeLens; 0]);
        let mut stale = analysis.clone();
        let config = stale.body_lexer_config.as_mut().unwrap();
        config.strict_quoting = !config.strict_quoting;
        assert_eq!(lenses(source, &stale), [] as [CodeLens; 0]);
        let mut missing = analysis.clone();
        missing.resolved_input = None;
        assert!(!missing.all_procs.is_empty());
        assert_eq!(lenses(source, &missing), [] as [CodeLens; 0]);
        let mut unavailable = analysis.clone();
        unavailable.analysis_context_unavailable = Some(tcl_registry::model::OverlayMiss {
            environment: environment.into(),
            overlay: u64::MAX - 404,
        });
        assert_eq!(lenses(source, &unavailable), [] as [CodeLens; 0]);
        let mut foreign_store = tcl_registry::CommandRegistry::build_default();
        let mut descriptor = foreign_store.get("set").unwrap().clone();
        descriptor.name = "source_currency_pack_control";
        foreign_store.insert(descriptor);
        let donor =
            source_currency_analysis(source, environment, std::sync::Arc::new(foreign_store));
        let mut foreign = analysis.clone();
        foreign.resolved_input = donor.resolved_input;
        assert_eq!(lenses(source, &foreign), [] as [CodeLens; 0]);
        assert_eq!(lenses(source, &analysis).len(), 1);
    }
}

#[test]
fn original_lenses_keep_repeated_and_opaque_source_declarations_without_ui_maps() {
    super::install_surfaces();
    // Implementation contract: naming.consumer.original-code-lens
    // docs/design/analysis/name-resolution-proofs/original-code-lens.md
    let source =
        r"proc p\uD800 {} {}; proc p\uD801 {} {}; proc repeated {} {}; proc repeated {value} {}";
    let mut analysis = tcl_diagnostics::analyser::Analyser::new().analyse(source, "tcl8.6");
    analysis.all_procs.clear();
    let lenses = code_lenses(
        source,
        Some(&analysis),
        None,
        "file:///lenses.tcl",
        Some(original_member_occurrence_census),
    );
    assert_eq!(lenses.len(), 4);
    assert_ne!(lenses[0].identity, lenses[1].identity);
    assert_ne!(lenses[2].identity, lenses[3].identity);
    assert!(
        lenses
            .iter()
            .all(|lens| lens.identity.as_ref().unwrap().is_current(
                "file:///lenses.tcl",
                source,
                &analysis
            ))
    );
    assert_eq!(
        code_lenses(
            "proc changed {} {}",
            Some(&analysis),
            None,
            "file:///lenses.tcl",
            Some(original_member_occurrence_census)
        ),
        [] as [CodeLens; 0]
    );
}

#[test]
fn lens_per_user_proc() {
    super::install_surfaces();
    let src = "proc foo {} {}\nproc bar {} {}\n";
    let analysis = analyse(src);
    let lenses = code_lenses(
        src,
        Some(&analysis),
        None,
        "",
        Some(original_member_occurrence_census),
    );
    assert_eq!(lenses.len(), 2, "{lenses:?}");
}

#[test]
fn lens_shows_zero_references_for_unused_proc() {
    super::install_surfaces();
    let src = "proc lonely {} {}\n";
    let analysis = analyse(src);
    let lenses = code_lenses(
        src,
        Some(&analysis),
        None,
        "",
        Some(original_member_occurrence_census),
    );
    assert_eq!(lenses.len(), 1);
    assert_eq!(lenses[0].command_title, "0 references");
}

#[test]
fn lens_shows_singular_for_one_reference() {
    super::install_surfaces();
    let src = "proc helper {} {}\nhelper\n";
    let analysis = analyse(src);
    let lenses = code_lenses(
        src,
        Some(&analysis),
        None,
        "",
        Some(original_member_occurrence_census),
    );
    let helper = lenses
        .iter()
        .find(|l| l.range.start_line == 0)
        .expect("helper lens");
    assert_eq!(helper.command_title, "1 reference");
}

#[test]
fn lens_counts_multiple_references() {
    super::install_surfaces();
    let src = "proc tool {} {}\ntool\ntool\ntool\n";
    let analysis = analyse(src);
    let lenses = code_lenses(
        src,
        Some(&analysis),
        None,
        "",
        Some(original_member_occurrence_census),
    );
    let tool = lenses
        .iter()
        .find(|l| l.range.start_line == 0)
        .expect("tool lens");
    assert_eq!(tool.command_title, "3 references");
}

#[test]
fn lens_anchors_at_proc_name_span() {
    super::install_surfaces();
    let src = "proc greet {} {}\n";
    let analysis = analyse(src);
    let lenses = code_lenses(
        src,
        Some(&analysis),
        None,
        "",
        Some(original_member_occurrence_census),
    );
    assert_eq!(lenses.len(), 1);
    // `greet` starts at column 5 (after `proc `).
    assert_eq!(lenses[0].range.start_character, 5);
}

#[test]
fn method_lens_counts_a_method_return_captured_dispatch_site() {
    super::install_surfaces();
    // The lens count comes from the same resolver Find
    // References uses, so a `$b greet` site typed only by the lattice's
    // method-return edge must be counted too.
    let src = "oo::class create A { method make {} { ::return [::B new] } }\n\
               oo::class create B { method greet {} { ::return \"hi\" } }\n\
               set a [A new]\n\
               set b [$a make]\n\
               $b greet\n";
    let analysis = analyse(src);
    let lenses = code_lenses(
        src,
        Some(&analysis),
        None,
        "",
        Some(original_member_occurrence_census),
    );
    let greet = lenses
        .iter()
        .find(|l| l.qname.contains("::method::greet"))
        .expect("greet method lens");
    assert_eq!(
        greet.command_title, "1 reference",
        "the lattice-typed `$b greet` site must be counted: {lenses:?}"
    );
}

/// #2585: an instance made through `rename C D` runs `C`'s declaration.
/// tclsh 8.6.18 and 9.0.4 run `x start`.
#[test]
fn method_lens_follows_a_renamed_class_2585() {
    super::install_surfaces();
    let src = "oo::class create C {\n    method start {} {}\n}\nrename C D\nD create x\nx start\n";
    let analysis = analyse(src);
    let lenses = code_lenses(
        src,
        Some(&analysis),
        None,
        "",
        Some(original_member_occurrence_census),
    );
    let start = lenses
        .iter()
        .find(|lens| lens.qname.contains("::method::start"))
        .expect("method lens");
    assert_eq!(
        start.command_title.trim_start_matches("at least "),
        "1 reference"
    );
}

// class lenses

#[test]
fn lens_per_class() {
    super::install_surfaces();
    let src = "oo::class create Greeter {}\noo::class create Helper {}\n";
    let analysis = analyse(src);
    // This is a positive class-source control: missing class inventory
    // must fail rather than silently skip the lens assertions.
    assert!(
        !analysis.all_classes.is_empty(),
        "positive class lens fixture must produce class metadata"
    );
    let lenses = code_lenses(
        src,
        Some(&analysis),
        None,
        "",
        Some(original_member_occurrence_census),
    );
    let class_lenses: Vec<_> = lenses
        .iter()
        .filter(|l| l.command_title.contains("reference"))
        .collect();
    assert!(class_lenses.len() >= 2, "{lenses:?}");
}

#[test]
fn lens_counts_class_constructor_calls() {
    super::install_surfaces();
    // `MyClass new` and `MyClass create instance` are
    // constructor calls — both contribute to the reference
    // count.
    let src = concat!(
        "oo::class create MyClass {}\n",
        "MyClass new\n",
        "MyClass create instance\n",
    );
    let analysis = analyse(src);
    assert!(
        !analysis.all_classes.is_empty(),
        "positive class lens fixture must produce class metadata"
    );
    let lenses = code_lenses(
        src,
        Some(&analysis),
        None,
        "",
        Some(original_member_occurrence_census),
    );
    let myclass_lens = lenses
        .iter()
        .find(|l| l.range.start_line == 0)
        .expect("class lens at line 0");
    // Two constructor calls.
    assert_eq!(
        myclass_lens.command_title, "2 references",
        "got {:?}",
        myclass_lens.command_title,
    );
}

// class-member lenses

#[test]
fn lens_counts_method_calls_within_class_body() {
    super::install_surfaces();
    // Intra-class self-dispatch in TclOO is `my greet`, not a bare
    // `greet` (a bare word resolves as a normal command, never the
    // object's method).  `greet` is dispatched twice from `twice`.
    let src = "oo::class create C {\n    method greet {} {}\n    method twice {} { my greet ; my greet }\n}\n";
    let analysis = analyse(src);
    assert!(
        !analysis.all_classes.is_empty(),
        "positive class lens fixture must produce class metadata"
    );
    let lenses = code_lenses(
        src,
        Some(&analysis),
        None,
        "",
        Some(original_member_occurrence_census),
    );
    // Find the lens anchored on line 1 (the `greet`
    // declaration's name span).
    let greet_lens = lenses
        .iter()
        .find(|l| l.range.start_line == 1)
        .expect("greet lens");
    assert_eq!(greet_lens.command_title, "2 references", "{lenses:?}");
}

#[test]
fn lens_bare_word_in_method_body_is_not_a_self_dispatch() {
    super::install_surfaces();
    // FP guard: a bare `greet` inside a sibling method body is a normal
    // command call, NOT TclOO self-dispatch (that is `my greet`), so it
    // must not be counted as a reference to the method.  The old
    // head-token heuristic wrongly counted these.  tclsh 8.6/9.0 raise
    // `invalid command name "greet"` here, but an embedding's `unknown`
    // or `::greet` can still reach the method, so the count stays partial.
    let src =
        "oo::class create C {\n    method greet {} {}\n    method other {} { greet ; greet }\n}\n";
    let analysis = analyse(src);
    assert!(
        !analysis.all_classes.is_empty(),
        "positive class lens fixture must produce class metadata"
    );
    let lenses = code_lenses(
        src,
        Some(&analysis),
        None,
        "",
        Some(original_member_occurrence_census),
    );
    let greet_lens = lenses
        .iter()
        .find(|l| l.range.start_line == 1)
        .expect("greet lens");
    assert_eq!(
        greet_lens.command_title, "References unavailable",
        "{lenses:?}"
    );
}

#[test]
fn lens_reports_zero_for_uncalled_method() {
    super::install_surfaces();
    let src = "oo::class create C {\n    method orphan {} {}\n}\n";
    let analysis = analyse(src);
    assert!(
        !analysis.all_classes.is_empty(),
        "positive class lens fixture must produce class metadata"
    );
    let lenses = code_lenses(
        src,
        Some(&analysis),
        None,
        "",
        Some(original_member_occurrence_census),
    );
    let orphan_lens = lenses
        .iter()
        .find(|l| l.range.start_line == 1)
        .expect("orphan lens");
    assert_eq!(orphan_lens.command_title, "0 references", "{lenses:?}");
}

// qname wiring: a method / classmethod lens must carry a
// non-empty `qname` matching `tcl_model::class_members::class_member_key`
// so the server treats it as resolvable (`has_qname` in
// `tcl-lsp-server`'s `code_lens` handler) and attaches a clickable
// `tcl-lsp.showReferences` command via `codeLens/resolve`, instead of
// leaving it an inert bare title.  The wire-level resolve round-trip
// itself is covered by
// `tcl-lsp-server`'s `code_lens_resolve_wires_show_references_command_for_method`
// / `..._for_classmethod` tests; these lock in the `qname` this crate
// hands the server.

#[test]
fn method_lens_carries_class_member_key_qname() {
    super::install_surfaces();
    // FN→TP for the shape with a `variable` and
    // `constructor` declared before the `method` in the class body.
    let src = "oo::class create Bar {\n   variable _options\n    constructor {args} {\n         set _options $args\n    }\n\n    method get {key} {\n        return [dict get $_options $key]\n    }\n\n}\nset b [Bar new]\nputs [$b get foo]\n";
    let analysis = analyse(src);
    let lenses = code_lenses(
        src,
        Some(&analysis),
        None,
        "",
        Some(original_member_occurrence_census),
    );
    let get_lens = lenses
        .iter()
        .find(|l| l.range.start_line == 6)
        .expect("get lens");
    assert_eq!(
        get_lens.qname,
        tcl_model::class_members::class_member_key("::Bar", "get", false),
        "{lenses:?}"
    );
    assert!(!get_lens.qname.is_empty(), "empty qname stays inert");
}

#[test]
fn classmethod_lens_carries_class_member_key_qname() {
    super::install_surfaces();
    let src = "oo::class create Factory {\n    classmethod make {} { return [Factory new] }\n}\n";
    let analysis = Analyser::new().analyse(src, "tcl9.0").clone();
    let lenses = code_lenses(
        src,
        Some(&analysis),
        None,
        "",
        Some(original_member_occurrence_census),
    );
    let make_lens = lenses
        .iter()
        .find(|l| l.range.start_line == 1)
        .expect("make lens");
    assert_eq!(
        make_lens.qname,
        tcl_model::class_members::class_member_key("::Factory", "make", true),
        "{lenses:?}"
    );
}

#[test]
fn method_and_classmethod_qnames_never_collide_on_same_name() {
    super::install_surfaces();
    // tclsh 9.0.4/9.1.0: classmethod writes the class side and an
    // instance-side forward, method writes the instance side, and the
    // later writer holds the instance side.
    //   C {method foo; classmethod foo}: info class methods C -all ->
    //     destroy foo; [C new] foo -> class; C foo -> class.
    //   D {classmethod foo; method foo}: [D new] foo -> inst;
    //     D foo -> class.
    let lenses = |src: &str| {
        let analysis = Analyser::new().analyse(src, "tcl9.0").clone();
        code_lenses(
            src,
            Some(&analysis),
            None,
            "",
            Some(original_member_occurrence_census),
        )
        .into_iter()
        .filter(|l| l.range.start_line == 1 || l.range.start_line == 2)
        .map(|l| (l.range.start_line, l.qname, l.command_title))
        .collect::<Vec<_>>()
    };
    // Method then classmethod: the method is superseded and has no
    // reference set; both dispatches reach the classmethod.
    let superseded = lenses(
        "oo::class create C {\n    method foo {} {return inst}\n    classmethod foo {} {return class}\n}\n[C new] foo\nC foo\n",
    );
    assert!(
        superseded.iter().any(|(line, _, title)| *line == 1
            && title.contains("superseded")
            && title.contains("classmethod")),
        "{superseded:?}"
    );
    assert!(
        superseded.contains(&(
            2,
            "::C::classmethod::foo".to_owned(),
            "2 references".to_owned()
        )),
        "{superseded:?}"
    );
    // Classmethod then method: two live members, distinct reference sets.
    let distinct = lenses(
        "oo::class create D {\n    classmethod foo {} {return class}\n    method foo {} {return inst}\n}\n[D new] foo\nD foo\n",
    );
    assert!(
        distinct.contains(&(
            1,
            "::D::classmethod::foo".to_owned(),
            "1 reference".to_owned()
        )),
        "{distinct:?}"
    );
    assert!(
        distinct.contains(&(2, "::D::method::foo".to_owned(), "1 reference".to_owned())),
        "{distinct:?}"
    );
}

// property-member lenses

/// `property` is Tcl 9.0+ — the shared `analyse()` helper above fixes the
/// dialect at 8.6, so these tests analyse at 9.0 directly (mirrors
/// `rename.rs`'s property-rename tests).
fn analyse90(source: &str) -> AnalysisResult {
    let mut a = Analyser::new();
    a.analyse(source, "tcl9.0").clone()
}

#[test]
fn lens_counts_property_my_dispatch_within_class_body() {
    super::install_surfaces();
    // tclsh 9.0.4/9.1.0: `property` is an `oo::configurable` definition
    // word; its accessors are `<ReadProp-size>` and `<WriteProp-size>`,
    // and `my size` raises `unknown method "size"`. The `my size` words
    // reference nothing, so the lens claims no count from them.
    let src = "oo::configurable create Widget {\n    property size -get {return $mySize} -set {set mySize $value}\n    method bump {} { my size ; my size }\n}\n";
    let analysis = analyse90(src);
    assert!(
        !analysis.all_classes.is_empty(),
        "positive class lens fixture must produce class metadata"
    );
    let lenses = code_lenses(
        src,
        Some(&analysis),
        None,
        "",
        Some(original_member_occurrence_census),
    );
    let size_lens = lenses
        .iter()
        .find(|l| l.range.start_line == 1)
        .expect("size lens");
    assert!(
        ["0 references", "References unavailable"].contains(&size_lens.command_title.as_str()),
        "{}",
        size_lens.command_title
    );
}

#[test]
fn lens_reports_zero_for_unused_property() {
    super::install_surfaces();
    let src = "oo::class create Widget {\n    property size\n}\n";
    let analysis = analyse90(src);
    assert!(
        !analysis.all_classes.is_empty(),
        "positive class lens fixture must produce class metadata"
    );
    let lenses = code_lenses(
        src,
        Some(&analysis),
        None,
        "",
        Some(original_member_occurrence_census),
    );
    let size_lens = lenses
        .iter()
        .find(|l| l.range.start_line == 1)
        .expect("size lens");
    assert_eq!(size_lens.command_title, "0 references", "{lenses:?}");
}

#[test]
fn property_lens_carries_class_property_key_qname() {
    super::install_surfaces();
    let src = "oo::class create Widget {\n    property size\n}\n";
    let analysis = analyse90(src);
    let lenses = code_lenses(
        src,
        Some(&analysis),
        None,
        "",
        Some(original_member_occurrence_census),
    );
    let size_lens = lenses
        .iter()
        .find(|l| l.range.start_line == 1)
        .expect("size lens");
    assert_eq!(
        size_lens.qname,
        tcl_model::class_members::class_property_key("::Widget", "size"),
        "{lenses:?}"
    );
    assert!(!size_lens.qname.is_empty(), "empty qname stays inert");
}

#[test]
fn property_qname_never_collides_with_a_same_named_method() {
    super::install_surfaces();
    // FP guard mirroring `method_and_classmethod_qnames_never_collide_on_same_name`:
    // methods and properties are independent tables, so a `property
    // color` and a `method color` on the same class must still get two
    // distinct, disambiguated lenses.
    let src = "oo::class create C {\n    property color\n    method color {} {}\n}\n";
    let analysis = analyse90(src);
    let lenses = code_lenses(
        src,
        Some(&analysis),
        None,
        "",
        Some(original_member_occurrence_census),
    );
    let qnames: std::collections::HashSet<&str> = lenses
        .iter()
        .filter(|l| l.range.start_line == 1 || l.range.start_line == 2)
        .map(|l| l.qname.as_str())
        .collect();
    assert_eq!(qnames.len(), 2, "{lenses:?}");
    assert!(qnames.contains("::C::property::color"), "{qnames:?}");
    assert!(qnames.contains("::C::method::color"), "{qnames:?}");
}

#[test]
fn lens_counts_each_name_independently_in_a_multi_name_property_declaration() {
    super::install_surfaces();
    // `property x y` declares two independent properties from one command
    // (verified structurally by `extract_property_defs`'s own
    // `property_subcommand_records_multiple_names` test) — each name must
    // get its own lens with its own independently-counted `my <name>`
    // dispatch sites, not a shared or merged count.
    let src = "oo::class create Widget {\n    property x y\n    method bump {} { my x ; my y ; my y }\n}\n";
    let analysis = analyse90(src);
    let lenses = code_lenses(
        src,
        Some(&analysis),
        None,
        "",
        Some(original_member_occurrence_census),
    );
    let x_lens = lenses
        .iter()
        .find(|l| l.qname == "::Widget::property::x")
        .expect("x lens");
    let y_lens = lenses
        .iter()
        .find(|l| l.qname == "::Widget::property::y")
        .expect("y lens");
    assert_eq!(x_lens.command_title, "1 reference", "{lenses:?}");
    assert_eq!(y_lens.command_title, "2 references", "{lenses:?}");
}

// constructor / destructor next-chain lenses

#[test]
fn constructor_lens_counts_subclass_next_chain() {
    super::install_surfaces();
    let src = "oo::class create Base {\n    constructor {} { }\n}\noo::class create Sub {\n    superclass Base\n    constructor {} { next }\n}\n";
    let analysis = analyse(src);
    let lenses = code_lenses(
        src,
        Some(&analysis),
        None,
        "",
        Some(original_member_occurrence_census),
    );
    let base_ctor_lens = lenses
        .iter()
        .find(|l| l.qname == "::Base::constructor")
        .expect("Base constructor lens");
    assert_eq!(base_ctor_lens.command_title, "1 reference", "{lenses:?}");
    // `Sub` also declares its own constructor, so it gets a lens too —
    // nothing chains *into* Sub's, so it reads zero.
    let sub_ctor_lens = lenses
        .iter()
        .find(|l| l.qname == "::Sub::constructor")
        .expect("Sub constructor lens");
    assert_eq!(sub_ctor_lens.command_title, "0 references", "{lenses:?}");
}

#[test]
fn destructor_lens_counts_subclass_next_chain() {
    super::install_surfaces();
    let src = "oo::class create Base {\n    destructor { }\n}\noo::class create Sub {\n    superclass Base\n    destructor { next }\n}\n";
    let analysis = analyse(src);
    let lenses = code_lenses(
        src,
        Some(&analysis),
        None,
        "",
        Some(original_member_occurrence_census),
    );
    let base_dtor_lens = lenses
        .iter()
        .find(|l| l.qname == "::Base::destructor")
        .expect("Base destructor lens");
    assert_eq!(base_dtor_lens.command_title, "1 reference", "{lenses:?}");
}

#[test]
fn constructor_lens_reports_zero_when_no_subclass_chains() {
    super::install_surfaces();
    let src = "oo::class create Base {\n    constructor {} { }\n}\n";
    let analysis = analyse(src);
    let lenses = code_lenses(
        src,
        Some(&analysis),
        None,
        "",
        Some(original_member_occurrence_census),
    );
    let ctor_lens = lenses
        .iter()
        .find(|l| l.qname == "::Base::constructor")
        .expect("constructor lens");
    assert_eq!(ctor_lens.command_title, "0 references", "{lenses:?}");
}

#[test]
fn class_with_no_explicit_constructor_or_destructor_gets_neither_lens() {
    super::install_surfaces();
    let src = "oo::class create Plain {\n    method use {} {}\n}\n";
    let analysis = analyse(src);
    let lenses = code_lenses(
        src,
        Some(&analysis),
        None,
        "",
        Some(original_member_occurrence_census),
    );
    assert!(
        lenses
            .iter()
            .all(|l| !l.qname.ends_with("::constructor") && !l.qname.ends_with("::destructor")),
        "{lenses:?}"
    );
}

#[test]
fn constructor_lens_carries_class_constructor_key_qname() {
    super::install_surfaces();
    let src = "oo::class create Bar {\n    constructor {} { }\n}\n";
    let analysis = analyse(src);
    let lenses = code_lenses(
        src,
        Some(&analysis),
        None,
        "",
        Some(original_member_occurrence_census),
    );
    let ctor_lens = lenses
        .iter()
        .find(|l| l.range.start_line == 1)
        .expect("constructor lens");
    assert_eq!(
        ctor_lens.qname,
        tcl_model::class_members::class_constructor_key("::Bar"),
        "{lenses:?}"
    );
}

// workspace-index: cross-document reference counts

#[test]
fn proc_lens_counts_cross_document_calls() {
    use tcl_ide_workspace::workspace_index::WorkspaceIndex;
    super::install_surfaces();
    // lib.tcl defines `helper` with no local callers;
    // consumer.tcl calls it twice.
    let lib_src = "proc helper {} {}\n";
    let lib = analyse(lib_src);
    let consumer = analyse("helper\nhelper\n");
    let index = WorkspaceIndex::from_documents([
        ("file:///lib.tcl", &lib),
        ("file:///consumer.tcl", &consumer),
    ]);
    // The lens on lib.tcl's `helper` counts the two
    // cross-document calls.
    let lenses = code_lenses(
        lib_src,
        Some(&lib),
        Some(&index),
        "file:///lib.tcl",
        Some(original_member_occurrence_census),
    );
    let helper = lenses
        .iter()
        .find(|l| l.range.start_line == 0)
        .expect("helper lens");
    assert_eq!(helper.command_title, "2 references", "{lenses:?}");
}

#[test]
fn proc_lens_without_workspace_counts_local_only() {
    super::install_surfaces();
    let src = "proc helper {} {}\nhelper\n";
    let analysis = analyse(src);
    let lenses = code_lenses(
        src,
        Some(&analysis),
        None,
        "",
        Some(original_member_occurrence_census),
    );
    let helper = lenses
        .iter()
        .find(|l| l.range.start_line == 0)
        .expect("helper lens");
    assert_eq!(helper.command_title, "1 reference", "{lenses:?}");
}

// The lens count must equal the reference list.

/// Parse an exact or lower-bound reference title into its observed count.
fn title_count(title: &str) -> usize {
    title
        .strip_prefix("at least ")
        .unwrap_or(title)
        .split_once(' ')
        .and_then(|(n, _)| n.parse().ok())
        .unwrap_or_else(|| panic!("unparseable lens title: {title:?}"))
}

/// The lens count for the proc at `name_line` must equal the number of
/// call sites `references` (the peek / Find All References) resolves
/// with `include_declaration = false`.
fn assert_lens_matches_references(src: &str, name_line: u32) {
    let analysis = analyse(src);
    let lenses = code_lenses(
        src,
        Some(&analysis),
        None,
        "",
        Some(original_member_occurrence_census),
    );
    let lens = lenses
        .iter()
        .find(|l| l.range.start_line == name_line)
        .unwrap_or_else(|| panic!("no lens on line {name_line}: {lenses:?}"));
    let refs = tcl_ide_nav::references::references(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        lens.range.start_line,
        lens.range.start_character,
        &analysis,
        false,
    );
    assert_eq!(
        title_count(&lens.command_title),
        refs.len(),
        "lens {:?} disagrees with references {:?} for source {src:?}",
        lens.command_title,
        refs,
    );
}

#[test]
fn lens_count_matches_references_forward_ref() {
    super::install_surfaces();
    // A call *before* the definition. tclsh 8.4-9.1 and jimsh stop at
    // `invalid command name "foo"`, so the call never reaches the proc:
    // the lens agrees with the resolver and counts nothing.
    let src = "foo\nproc foo {} {}\n";
    assert_lens_matches_references(src, 1);
    let analysis = analyse(src);
    let lenses = code_lenses(
        src,
        Some(&analysis),
        None,
        "",
        Some(original_member_occurrence_census),
    );
    let foo = lenses
        .iter()
        .find(|l| l.range.start_line == 1)
        .expect("foo lens");
    assert_eq!(foo.command_title, "0 references", "{lenses:?}");
}

#[test]
fn lens_count_matches_references_after_def() {
    super::install_surfaces();
    assert_lens_matches_references("proc foo {} {}\nfoo\n", 0);
}

#[test]
fn lens_count_matches_references_qualified_call() {
    super::install_surfaces();
    assert_lens_matches_references("proc foo {} {}\n::foo\n", 0);
}

#[test]
fn lens_count_matches_references_ns_qualified_call() {
    super::install_surfaces();
    assert_lens_matches_references("namespace eval ns { proc foo {} {} }\nns::foo\n", 0);
}

#[test]
fn lens_count_matches_references_call_inside_body() {
    super::install_surfaces();
    assert_lens_matches_references("proc foo {} {}\nproc bar {} { foo }\n", 0);
}

#[test]
fn lens_count_matches_references_cmd_substitution() {
    super::install_surfaces();
    assert_lens_matches_references("proc foo {} {}\nset x [foo]\n", 0);
}

#[test]
fn lens_count_matches_references_unused_proc() {
    super::install_surfaces();
    assert_lens_matches_references("proc foo {} {}\n", 0);
}

#[test]
fn lens_count_matches_references_same_name_other_namespace() {
    super::install_surfaces();
    // The namespace-aware resolver must not count a same-named proc
    // call from a different namespace; the lens count follows it so the
    // two can never drift (the precise divergence this guards against).
    let src = concat!(
        "namespace eval a { proc helper {} {} }\n",
        "namespace eval b { proc helper {} {} ; helper }\n",
    );
    assert_lens_matches_references(src, 0); // a::helper
    assert_lens_matches_references(src, 1); // b::helper
}

#[test]
fn lens_does_not_credit_ambiguous_forward_ref_to_other_namespace() {
    super::install_surfaces();
    // A forward `foo` call inside namespace `a`, with both `::a::foo`
    // and `::b::foo` defined. tclsh 8.4-9.1 stop at `invalid command
    // name "foo"` before `::a::foo` exists, so neither proc is called.
    // A tail-name resolver would attribute the unresolved call to *both*
    // procs, falsely showing `1 reference` above each of them.
    let src = concat!(
        "namespace eval a { foo ; proc foo {} {} }\n",
        "namespace eval b { proc foo {} {} }\n",
    );
    let analysis = analyse(src);
    let lenses = code_lenses(
        src,
        Some(&analysis),
        None,
        "",
        Some(original_member_occurrence_census),
    );
    let by_qname = |q: &str| {
        lenses
            .iter()
            .find(|l| l.qname == q)
            .unwrap_or_else(|| panic!("no lens for {q}: {lenses:?}"))
    };
    assert_eq!(
        by_qname("::a::foo").command_title,
        "0 references",
        "{lenses:?}"
    );
    assert_eq!(
        by_qname("::b::foo").command_title,
        "0 references",
        "{lenses:?}"
    );
}

// A method lens must count external `$obj method` sites.
//
// TP  — a real reference (`$obj method`, `my method`) is counted.
// FP  — a non-reference (`dict get`, a bare word) is *not* counted.
// TN  — a method with genuinely no references reads `0 references`.
// FN  — an external `$obj method` call, which a body-head heuristic
//       misses, is counted.

/// The shared fixture for the four cases above.
const ISSUE_864_SRC: &str = concat!(
    "oo::class create Bar {\n",
    "   variable _options\n",
    "    constructor {args} {\n",
    "         set _options $args\n",
    "    }\n",
    "\n",
    "    method get {key} {\n",
    "        return [dict get $_options $key]\n",
    "    }\n",
    "\n",
    "}\n",
    "set b [Bar new]\n",
    "puts [$b get foo]\n",
);

#[test]
fn lens_counts_external_obj_method_call_issue_864() {
    super::install_surfaces();
    // The known Bar instance supplies one reference to its get method.
    let analysis = analyse(ISSUE_864_SRC);
    assert!(!analysis.all_classes.is_empty(), "class not analysed");
    let lenses = code_lenses(
        ISSUE_864_SRC,
        Some(&analysis),
        None,
        "",
        Some(original_member_occurrence_census),
    );
    let get_lens = lenses
        .iter()
        .find(|l| l.range.start_line == 6)
        .expect("method get lens on line 6");
    // original-method-candidates.md: a census with a `dict` call or a dynamic
    // head is partial, so a positive count is a lower bound.
    assert_eq!(get_lens.command_title, "at least 1 reference", "{lenses:?}");
}

#[test]
fn lens_matches_peek_for_issue_864_method() {
    super::install_surfaces();
    // The lens count and Find All References must agree exactly.
    assert_lens_matches_references(ISSUE_864_SRC, 6);
}

#[test]
fn lens_does_not_count_dict_get_as_method_ref() {
    super::install_surfaces();
    // FP guard: the method is named `get` and its own body contains
    // `dict get $_options $key`.  The `get` word there is the `dict`
    // ensemble subcommand, not a dispatch of the method, so it must not
    // inflate the count.  With only the external `$b get foo`, the count
    // is exactly 1.
    let analysis = analyse(ISSUE_864_SRC);
    let lenses = code_lenses(
        ISSUE_864_SRC,
        Some(&analysis),
        None,
        "",
        Some(original_member_occurrence_census),
    );
    let get_lens = lenses
        .iter()
        .find(|l| l.range.start_line == 6)
        .expect("method get lens");
    // original-method-candidates.md: a census with a `dict` call or a dynamic
    // head is partial, so a positive count is a lower bound.
    assert_eq!(get_lens.command_title, "at least 1 reference", "{lenses:?}");
}

#[test]
fn lens_counts_multiple_external_obj_method_calls() {
    super::install_surfaces();
    // TP: two distinct instances each dispatch `bark` once.
    let src = concat!(
        "oo::class create Dog {\n",
        "    method bark {} {}\n",
        "}\n",
        "set a [Dog new]\n",
        "set b [Dog new]\n",
        "$a bark\n",
        "puts [$b bark]\n",
    );
    let analysis = analyse(src);
    assert!(
        !analysis.all_classes.is_empty(),
        "positive class lens fixture must produce class metadata"
    );
    let lenses = code_lenses(
        src,
        Some(&analysis),
        None,
        "",
        Some(original_member_occurrence_census),
    );
    let bark = lenses
        .iter()
        .find(|l| l.range.start_line == 1)
        .expect("bark lens");
    assert_eq!(bark.command_title, "2 references", "{lenses:?}");
}

#[test]
fn lens_counts_obj_method_from_create_instance() {
    super::install_surfaces();
    // TP: `Dog create rex` binds `rex` as a Dog instance command, so
    // `rex bark` is a method dispatch.
    let src = concat!(
        "oo::class create Dog {\n",
        "    method bark {} {}\n",
        "}\n",
        "Dog create rex\n",
        "rex bark\n",
    );
    let analysis = analyse(src);
    assert!(
        !analysis.all_classes.is_empty(),
        "positive class lens fixture must produce class metadata"
    );
    let lenses = code_lenses(
        src,
        Some(&analysis),
        None,
        "",
        Some(original_member_occurrence_census),
    );
    let bark = lenses
        .iter()
        .find(|l| l.range.start_line == 1)
        .expect("bark lens");
    assert_eq!(bark.command_title, "1 reference", "{lenses:?}");
}

#[test]
fn lens_counts_inherited_method_on_subclass_instance() {
    super::install_surfaces();
    // TP + inheritance: `Base`'s `speak` is inherited by `Derived`; a
    // `Derived` instance dispatching `speak` resolves to `Base`'s copy,
    // so it counts toward `Base::speak`'s lens.
    let src = concat!(
        "oo::class create Base {\n",
        "    method speak {} {}\n",
        "}\n",
        "oo::class create Derived {\n",
        "    superclass Base\n",
        "}\n",
        "set d [Derived new]\n",
        "$d speak\n",
    );
    let analysis = analyse(src);
    assert!(
        !analysis.all_classes.is_empty(),
        "positive class lens fixture must produce class metadata"
    );
    let lenses = code_lenses(
        src,
        Some(&analysis),
        None,
        "",
        Some(original_member_occurrence_census),
    );
    let speak = lenses
        .iter()
        .find(|l| l.range.start_line == 1)
        .expect("speak lens");
    assert_eq!(speak.command_title, "at least 1 reference", "{lenses:?}");
    assert_eq!(
        speak.reference_coverage,
        Some(ReadonlyReferenceCoverage::Partial)
    );
    assert_lens_matches_references(src, 1);
}

#[test]
fn lens_matches_peek_for_inherited_method_with_subclass_my_dispatch() {
    super::install_surfaces();
    // The lens uses `method_references_for_class`, which counts
    // a `my speak` call in an *inheriting* subclass body; the peek from the
    // declaration counts it too through the same resolver, so lens
    // and peek can't drift.  Here `Base::speak` is referenced by `Derived`'s
    // `my speak` and by `$d speak` — two sites.
    let src = concat!(
        "oo::class create Base {\n",
        "    method speak {} {}\n",
        "}\n",
        "oo::class create Derived {\n",
        "    superclass Base\n",
        "    method twice {} { my speak }\n",
        "}\n",
        "set d [Derived new]\n",
        "$d speak\n",
    );
    let analysis = analyse(src);
    assert!(
        !analysis.all_classes.is_empty(),
        "positive class lens fixture must produce class metadata"
    );
    let lenses = code_lenses(
        src,
        Some(&analysis),
        None,
        "",
        Some(original_member_occurrence_census),
    );
    let speak = lenses
        .iter()
        .find(|l| l.range.start_line == 1)
        .expect("speak lens");
    assert_eq!(speak.command_title, "at least 2 references", "{lenses:?}");
    assert_eq!(
        speak.reference_coverage,
        Some(ReadonlyReferenceCoverage::Partial)
    );
    // Lens and peek (from the `Base::speak` declaration) must agree.
    assert_lens_matches_references(src, 1);
}

#[test]
fn lens_counts_superclass_my_dispatch_to_a_subclass_method_2497() {
    super::install_surfaces();
    let src = concat!(
        "oo::class create BaseAxis {\n",
        "    method preparePosition {bj} {\n",
        "        my CalculateAxisPosition\n",
        "    }\n",
        "}\n",
        "oo::class create YAxis {\n",
        "    superclass BaseAxis\n",
        "    method CalculateAxisPosition {} {}\n",
        "}\n",
    );
    let analysis = analyse(src);
    let lenses = code_lenses(
        src,
        Some(&analysis),
        None,
        "",
        Some(original_member_occurrence_census),
    );
    let target = lenses
        .iter()
        .find(|l| l.range.start_line == 7)
        .expect("CalculateAxisPosition lens");
    assert_eq!(target.command_title, "1 reference", "{lenses:?}");
    assert_lens_matches_references(src, 7);
}

/// A private method is invisible to a superclass `my` dispatch (tclsh 9.0.4:
/// `unknown method`), so that call is no reference to it.
#[test]
fn lens_skips_superclass_my_dispatch_to_a_private_subclass_method_2497() {
    super::install_surfaces();
    let src = concat!(
        "oo::class create BaseAxis {\n",
        "    method preparePosition {bj} {\n",
        "        my CalculateAxisPosition\n",
        "    }\n",
        "}\n",
        "oo::class create YAxis {\n",
        "    superclass BaseAxis\n",
        "    private method CalculateAxisPosition {} {}\n",
        "}\n",
    );
    let analysis = analyse90(src);
    let lenses = code_lenses(
        src,
        Some(&analysis),
        None,
        "",
        Some(original_member_occurrence_census),
    );
    let target = lenses
        .iter()
        .find(|l| l.range.start_line == 7)
        .expect("CalculateAxisPosition lens");
    // The superclass selector then dispatches to nothing, so the census
    // cannot be complete.
    assert_eq!(target.command_title, "References unavailable", "{lenses:?}");
}

#[test]
fn lens_counts_namespaced_class_method() {
    super::install_surfaces();
    // TP: a class defined inside a namespace, instance created and its
    // method dispatched — the qualified-name resolution must hold up.
    let src = concat!(
        "namespace eval app {\n",
        "    oo::class create Widget {\n",
        "        method render {} {}\n",
        "    }\n",
        "}\n",
        "set w [app::Widget new]\n",
        "$w render\n",
    );
    let analysis = analyse(src);
    assert!(
        !analysis.all_classes.is_empty(),
        "positive class lens fixture must produce class metadata"
    );
    let lenses = code_lenses(
        src,
        Some(&analysis),
        None,
        "",
        Some(original_member_occurrence_census),
    );
    // `method render` sits on line 2.
    let render = lenses
        .iter()
        .find(|l| l.range.start_line == 2)
        .expect("render lens");
    assert_eq!(render.command_title, "1 reference", "{lenses:?}");
    assert_lens_matches_references(src, 2);
}

#[test]
fn lens_counts_obj_method_call_inside_proc_body() {
    super::install_surfaces();
    // TP: the dispatch lives inside a proc body, which the top-level
    // segment scan skips — the resolver descends proc bodies explicitly.
    let src = concat!(
        "oo::class create Dog {\n",
        "    method bark {} {}\n",
        "}\n",
        "set d [Dog new]\n",
        "proc run {} {\n",
        "    global d\n",
        "    $d bark\n",
        "}\n",
    );
    let analysis = analyse(src);
    assert!(
        !analysis.all_classes.is_empty(),
        "positive class lens fixture must produce class metadata"
    );
    let lenses = code_lenses(
        src,
        Some(&analysis),
        None,
        "",
        Some(original_member_occurrence_census),
    );
    let bark = lenses
        .iter()
        .find(|l| l.range.start_line == 1)
        .expect("bark lens");
    // original-method-candidates.md: a census with a `dict` call or a dynamic
    // head is partial, so a positive count is a lower bound.
    assert_eq!(bark.command_title, "at least 1 reference", "{lenses:?}");
}

#[test]
fn lens_unknown_instance_method_is_not_counted() {
    super::install_surfaces();
    // TN/FP guard: `$x bark` where `x` has no recorded class is not a
    // resolvable dispatch, so it must not count toward `Dog::bark`.
    // tclsh 8.6/9.0: with `x` unset the site raises `can't read "x"`, but
    // an embedding that sets `x` can reach `bark`, so the count stays
    // partial.
    let src = concat!(
        "oo::class create Dog {\n",
        "    method bark {} {}\n",
        "}\n",
        "$x bark\n",
    );
    let analysis = analyse(src);
    assert!(
        !analysis.all_classes.is_empty(),
        "positive class lens fixture must produce class metadata"
    );
    let lenses = code_lenses(
        src,
        Some(&analysis),
        None,
        "",
        Some(original_member_occurrence_census),
    );
    let bark = lenses
        .iter()
        .find(|l| l.range.start_line == 1)
        .expect("bark lens");
    assert_eq!(bark.command_title, "References unavailable", "{lenses:?}");
}

#[test]
fn lens_classmethod_count_matches_peek() {
    super::install_surfaces();
    // A class-side method (`classmethod`) gets a lens, and its count must
    // equal the peek exactly.  External class-side dispatch (`Factory
    // build`) is not an instance-receiver form, so the count is 0 here —
    // and the peek agrees, which is the invariant under test.
    let src = concat!(
        "oo::class create Factory {\n",
        "    classmethod build {} {}\n",
        "}\n",
        "Factory build\n",
    );
    let analysis = Analyser::new().analyse(src, "tcl9.0").clone();
    // Locate the classmethod lens by name span; skip if the analyser
    // build for this dialect didn't record the class-side method.
    let build_span = match analysis
        .all_classes
        .values()
        .find_map(|c| c.class_methods.get("build"))
    {
        Some(m) if !m.name_span.is_empty() => m.name_span,
        _ => return,
    };
    let li = LineIndex::new(src);
    let name_line = li.position_at_utf16(build_span.start(), src).line;
    assert_lens_matches_references(src, name_line);
}

// `lens_qname_exists` — `codeLens/resolve`'s targeted existence check.

#[test]
fn lens_qname_exists_finds_a_plain_proc() {
    super::install_surfaces();
    let analysis = analyse("proc foo {} {}\n");
    assert!(lens_qname_exists(&analysis, "::foo"));
    assert!(!lens_qname_exists(&analysis, "::bar"));
}

#[test]
fn lens_qname_exists_finds_a_plain_class() {
    super::install_surfaces();
    let analysis = analyse("oo::class create Widget {}\n");
    assert!(
        !analysis.all_classes.is_empty(),
        "positive class lens fixture must produce class metadata"
    );
    assert!(lens_qname_exists(&analysis, "::Widget"));
    assert!(!lens_qname_exists(&analysis, "::Other"));
}

#[test]
fn lens_qname_exists_finds_a_method_and_classmethod_and_disambiguates() {
    super::install_surfaces();
    let src = "oo::class create C {\n    method foo {} {}\n    classmethod foo {} {}\n}\n";
    let analysis = analyse(src);
    assert!(lens_qname_exists(
        &analysis,
        &tcl_model::class_members::class_member_key("::C", "foo", false)
    ));
    assert!(lens_qname_exists(
        &analysis,
        &tcl_model::class_members::class_member_key("::C", "foo", true)
    ));
    // A name neither table declares must not exist.
    assert!(!lens_qname_exists(
        &analysis,
        &tcl_model::class_members::class_member_key("::C", "missing", false)
    ));
}

#[test]
fn lens_qname_exists_finds_a_property() {
    super::install_surfaces();
    let src = "oo::class create Widget {\n    property size\n}\n";
    let analysis = analyse90(src);
    assert!(lens_qname_exists(
        &analysis,
        &tcl_model::class_members::class_property_key("::Widget", "size")
    ));
    assert!(!lens_qname_exists(
        &analysis,
        &tcl_model::class_members::class_property_key("::Widget", "missing")
    ));
}

#[test]
fn lens_qname_exists_finds_constructor_and_destructor() {
    super::install_surfaces();
    let src = "oo::class create Bar {\n    constructor {} {}\n    destructor {}\n}\n";
    let analysis = analyse(src);
    assert!(lens_qname_exists(
        &analysis,
        &tcl_model::class_members::class_constructor_key("::Bar")
    ));
    assert!(lens_qname_exists(
        &analysis,
        &tcl_model::class_members::class_destructor_key("::Bar")
    ));
    // A class with no explicit constructor/destructor gets neither.
    let plain = analyse("oo::class create Plain {\n    method use {} {}\n}\n");
    assert!(!lens_qname_exists(
        &plain,
        &tcl_model::class_members::class_constructor_key("::Plain")
    ));
    assert!(!lens_qname_exists(
        &plain,
        &tcl_model::class_members::class_destructor_key("::Plain")
    ));
}

#[test]
fn lens_qname_exists_rejects_an_unrelated_qname() {
    super::install_surfaces();
    let src = "proc foo {} {}\noo::class create Bar {\n    method m {} {}\n}\n";
    let analysis = analyse(src);
    assert!(!lens_qname_exists(&analysis, "::nope"));
    assert!(!lens_qname_exists(&analysis, "::Bar::method::nope"));
    assert!(!lens_qname_exists(&analysis, "::NoSuchClass::method::m"));
}

#[test]
fn original_lens_reporting_keys_keep_owner_currency_and_ignore_display_maps() {
    super::install_surfaces();
    let source = "namespace eval N {proc helper {} {}}\n";
    let mut analysis = analyse(source);
    assert!(lens_qname_exists(&analysis, "helper"));
    assert!(lens_qname_exists(&analysis, "::N::helper"));
    assert!(!lens_qname_exists(&analysis, "::helper"));
    analysis.all_procs.clear();
    assert!(lens_qname_exists(&analysis, "helper"));
    assert!(lens_qname_exists(&analysis, "::N::helper"));
    analysis.resolved_input = None;
    assert!(!lens_qname_exists(&analysis, "helper"));
    assert!(!lens_qname_exists(&analysis, "::N::helper"));
}

#[test]
fn original_class_member_reporting_keys_require_current_source_without_display_maps() {
    super::install_surfaces();
    let source = "oo::class create C {method foo {} {}; classmethod foo {} {}}\n";
    let mut analysis = analyse(source);
    analysis.all_classes.clear();
    for class_side in [false, true] {
        assert!(lens_qname_exists(
            &analysis,
            &tcl_model::class_members::class_member_key("::C", "foo", class_side),
        ));
        assert!(!lens_qname_exists(
            &analysis,
            &tcl_model::class_members::class_member_key("::Other", "foo", class_side),
        ));
    }
    analysis.resolved_input = None;
    for class_side in [false, true] {
        assert!(!lens_qname_exists(
            &analysis,
            &tcl_model::class_members::class_member_key("::C", "foo", class_side),
        ));
    }
}

#[test]
fn lens_qname_exists_agrees_with_code_lenses_output() {
    super::install_surfaces();
    // Structural parity: every qname `code_lenses` actually emits a lens
    // for must be found by the targeted check, and nothing else is.
    let src = concat!(
        "proc helper {} {}\n",
        "oo::class create Bar {\n",
        "    variable _x\n",
        "    constructor {} { set _x 0 }\n",
        "    destructor {}\n",
        "    method get {} { return $_x }\n",
        "    classmethod make {} { return [Bar new] }\n",
        "    property colour\n",
        "}\n",
        "helper\n",
        "set b [Bar new]\n",
        "$b get\n",
    );
    let analysis = analyse90(src);
    let lenses = code_lenses(
        src,
        Some(&analysis),
        None,
        "",
        Some(original_member_occurrence_census),
    );
    assert!(!lenses.is_empty(), "sanity: some lenses expected");
    for lens in &lenses {
        assert!(
            lens_qname_exists(&analysis, &lens.qname),
            "code_lenses emitted a qname the targeted check rejects: {}",
            lens.qname,
        );
    }
}

use tcl_ide_names::declarations::OriginalDeclarationDocument;

#[test]
fn lens_headers_keep_superseded_allocations_and_independent_uri_owners() {
    super::install_surfaces();
    let source = "proc p {} {}\nproc p {} {return second}\n";
    let analysis = Analyser::new().analyse(source, "tcl");
    let documents = [OriginalDeclarationDocument {
        uri: "file:///a.tcl",
        source,
        analysis: &analysis,
    }];
    let lenses = logical_source_lenses(documents[0].uri, &documents).unwrap();
    assert_eq!(lenses.len(), 2);
    assert_ne!(lenses[0].identity(), lenses[1].identity());
    assert_ne!(lenses[0].range(), lenses[1].range());
    assert!(
        lenses
            .iter()
            .all(|lens| lens.identity().is_current_in(&documents))
    );
    let foreign = [OriginalDeclarationDocument {
        uri: "file:///b.tcl",
        source,
        analysis: &analysis,
    }];
    assert!(
        lenses
            .iter()
            .all(|lens| !lens.identity().is_current_in(&foreign))
    );
    let duplicate = [documents[0], documents[0]];
    assert!(!lenses[0].identity().is_current_in(&duplicate));
    assert!(logical_source_lenses(documents[0].uri, &duplicate).is_none());
    let native = Analyser::new().analyse(source, "tcl8.6");
    let native_documents = [OriginalDeclarationDocument {
        uri: documents[0].uri,
        source,
        analysis: &native,
    }];
    assert!(logical_source_lenses(documents[0].uri, &native_documents).is_none());
    let other = logical_source_lenses(foreign[0].uri, &foreign).unwrap();
    assert_ne!(lenses[0].identity(), other[0].identity());
    assert!(
        !lenses[0]
            .identity()
            .is_current(documents[0].uri, "proc p {} {}", &analysis)
    );
}

#[test]
fn genuine_call_sites_are_partial_reference_evidence_and_stale_source_refuses() {
    super::install_surfaces();
    let source = "proc helper {} {}\nproc caller {} {helper}\n";
    let analysis = Analyser::new().analyse(source, "tcl");
    let documents = [OriginalDeclarationDocument {
        uri: "file:///calls.tcl",
        source,
        analysis: &analysis,
    }];
    let lenses = logical_source_lenses(documents[0].uri, &documents).unwrap();
    let helper = lenses
        .iter()
        .find(|lens| lens.range().start_line == 0)
        .unwrap();
    let report = logical_lens_reference_advice(helper.identity(), &documents).unwrap();
    assert_eq!(report.possible_source_targets().len(), 1);
    assert_eq!(report.possible_source_targets()[0].0, documents[0].uri);
    assert_eq!(report.possible_source_targets()[0].1.start_line, 1);
    assert_eq!(report.coverage(), ReadonlyReferenceCoverage::Partial);
    assert!(report.is_current(&documents));
    let changed = "proc helper {} {}\nproc caller {} {other}\n";
    let changed_analysis = Analyser::new().analyse(changed, "tcl");
    let current = [OriginalDeclarationDocument {
        uri: documents[0].uri,
        source: changed,
        analysis: &changed_analysis,
    }];
    assert!(!report.is_current(&current));
    assert!(logical_lens_reference_advice(helper.identity(), &current).is_none());
}

#[test]
fn class_call_keeps_actual_local_factory_and_does_not_borrow_equal_foreign_bytes() {
    super::install_surfaces();
    let source = "oo::class create C {method m {} {}}\nC create item\n";
    let analysis = Analyser::new().analyse(source, "tcl");
    let documents = [
        OriginalDeclarationDocument {
            uri: "file:///a.tcl",
            source,
            analysis: &analysis,
        },
        OriginalDeclarationDocument {
            uri: "file:///b.tcl",
            source,
            analysis: &analysis,
        },
    ];
    let lenses = logical_source_lenses(documents[0].uri, &documents).unwrap();
    let class = lenses.iter().find(|lens| lens.label() == "::C").unwrap();
    let report = logical_lens_reference_advice(class.identity(), &documents).unwrap();
    assert!(report.is_current(&documents));
    assert_eq!(report.coverage(), ReadonlyReferenceCoverage::Partial);
    assert_eq!(report.possible_source_targets().len(), 1);
    assert_eq!(report.possible_source_targets()[0].0, documents[0].uri);
    assert_eq!(report.possible_source_targets()[0].1.start_line, 1);
    let only_foreign = [documents[1]];
    assert!(!class.identity().is_current_in(&only_foreign));
    assert!(logical_lens_reference_advice(class.identity(), &only_foreign).is_none());
}

#[test]
fn native_own_object_method_lens_keeps_identity_when_class_display_key_is_unavailable() {
    super::install_surfaces();
    let source = r"oo::class create C {}; C create object; oo::objdefine object method p\uD800 {} {}; object p\uD800";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    let configuration = analysis.original_object_configurations().next().unwrap();
    let method = configuration.members().declarations().next().unwrap();
    let identity =
        tcl_ide_model::source_declaration::OriginalDeclarationIdentity::for_object_method(
            "file:///object.tcl",
            source,
            &analysis,
            configuration.target(),
            method,
        )
        .unwrap();
    assert!(identity.class_metadata(&analysis).is_none());
    let lenses = code_lenses(
        source,
        Some(&analysis),
        None,
        identity.uri(),
        Some(original_member_occurrence_census),
    );
    let lens = lenses
        .iter()
        .find(|lens| lens.identity.as_ref() == Some(&identity))
        .unwrap();
    assert_eq!(lens.qname, identity.label());
    assert_eq!(lens.identity.as_ref(), Some(&identity));
}

/// Each method of an `oo::define` body gets one lens, however many the body declares.
#[test]
fn one_lens_per_method_of_an_oo_define_body_2573() {
    super::install_surfaces();
    for methods in [1, 2, 3] {
        use std::fmt::Write as _;
        let mut src = String::from("oo::class create Browser\noo::define Browser {\n");
        for index in 0..methods {
            writeln!(src, "    method m{index} {{}} {{ return {index} }}").unwrap();
        }
        src.push_str("}\n");
        let analysis = analyse(&src);
        let lenses = code_lenses(
            &src,
            Some(&analysis),
            None,
            "",
            Some(original_member_occurrence_census),
        );
        for line in 2..2 + methods {
            let on_line = lenses.iter().filter(|l| l.range.start_line == line).count();
            assert_eq!(on_line, 1, "{methods} methods, line {line}: {lenses:?}");
        }
    }
}

mod tests {
    use super::{CodeLens, code_lenses, original_member_occurrence_census};

    #[test]
    fn empty_lenses_when_analysis_is_none() {
        assert_eq!(
            code_lenses(
                "proc foo {} {}\n",
                None,
                None,
                "",
                Some(original_member_occurrence_census)
            ),
            [] as [CodeLens; 0]
        );
    }
}

/// A class named by a substitution is not a class literally named `$n`, so
/// it has no lens and the `foreach` variable is no reference to it (#2584).
#[test]
fn a_substituted_class_name_has_no_class_lens_2584() {
    super::install_surfaces();
    let src = concat!(
        "foreach n {A B C} {\n",
        "    oo::class create $n {\n",
        "        method StartBrowser {exe address tmpfile} {\n",
        "            return 0\n",
        "        }\n",
        "    }\n",
        "}\n",
    );
    let analysis = analyse(src);
    let lenses = code_lenses(
        src,
        Some(&analysis),
        None,
        "",
        Some(original_member_occurrence_census),
    );
    assert!(lenses.iter().all(|l| l.range.start_line != 1), "{lenses:?}");
}

#[test]
fn object_own_method_lens_counts_its_receiver_call_2597() {
    super::install_surfaces();
    let src = "oo::class create C {}\nC create one\noo::objdefine one method ping {} { return pong }\none ping\nC create two\ntwo ping\n";
    let analysis = analyse(src);
    let lenses = code_lenses(
        src,
        Some(&analysis),
        None,
        "",
        Some(original_member_occurrence_census),
    );
    let ping = lenses
        .iter()
        .find(|lens| lens.range.start_line == 2)
        .expect("ping lens");
    assert_eq!(ping.command_title, "1 reference", "{lenses:?}");
}
