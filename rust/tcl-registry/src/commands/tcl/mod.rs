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

//! Tcl core command specifications — one file per command.

// A few Tcl commands use the `::` namespace separator → double
// underscores in module names (e.g. `tcl__build_info` for `tcl::build-info`).
// Suppress the snake_case warnings for these.
#![allow(non_snake_case)]

/// Explicit ordering policy of the cross-editor static source display,
/// registered in [`HOOKS`]. Rows remain conditional on the actual authored
/// descriptors; this recipe selects no runtime command or definition member.
/// New option rows append after this historical prefix so existing
/// alternatives retain their precedence.
const STATIC_DISPLAY: crate::source_navigation::StaticDisplayRecipe =
    crate::source_navigation::StaticDisplayRecipe {
        named_callables: &["proc", "method"],
        constructors: &["constructor"],
        classes: &[
            ("oo::class", Some("create")),
            ("oo::define", None),
            ("oo::objdefine", None),
            ("itcl::class", None),
        ],
        class_references: &["superclass", "mixin"],
        regex_commands: &["regexp", "regsub"],
        regex_terminator: "--",
        regex_options: &[
            "-nocase",
            "-expanded",
            "-line",
            "-linestop",
            "-lineanchor",
            "-indices",
            "-all",
            "-inline",
            "-about",
            "-start",
        ],
    };

mod hooks;
pub(crate) use hooks::HOOKS;

mod after_;
mod alias_;
mod append_;
mod apply;
mod array_;
mod auto_execok;
mod auto_import;
mod auto_load;
mod auto_load_index;
mod auto_mkindex;
mod auto_mkindex_old;
mod auto_qualify;
mod auto_reset;
mod binary_;
mod break_;
mod case_;
mod catch_;
mod cd;
mod chan_;
mod clock_;
mod close_;
mod concat_;
mod const_;
mod continue_;
mod coroinject;
mod coroprobe;
mod coroutine;
mod dict;
mod encoding_;
mod eof_;
mod error_;
mod eval_;
mod exec_;
mod exists_;
mod exit_;
mod jim_arithmetic;
mod jim_loop;
pub use exists_::{JimExistsDialect, NativeJimExistsKind, NativeJimExistsProtocol};
mod expr_;
mod fblocked;
mod fconfigure_;
pub use exec_::resolve_exec_switch;
pub use fconfigure_::resolve_fconfigure_option;
mod fcopy;
mod file_;
mod fileevent;
mod flush_;
mod for_;
mod foreach_;
mod foreachline;
mod format_;
pub(crate) use format_::fold_format;
mod fpclassify;
mod gets_;
mod glob_;
mod global_;
mod if_;
mod incr_;
mod info_;
mod info_jim;
pub use crate::native_tcloo_info::InfoOoEnsembleKind;
pub use info_::{
    InfoOoPropertiesOption, InfoOoSubcommands, info_oo_subcommands,
    resolve_info_oo_properties_option, resolve_info_oo_properties_option_original,
};
pub use info_jim::{
    JimInfoDialect, NativeJimAliasLookupFailure, NativeJimCommandInventory,
    NativeJimCommandInventoryKind, NativeJimInfoDispatch, NativeJimInfoProtocol,
    NativeJimInfoReport, NativeJimInfoScope, NativeJimVariableInventoryKind,
};
mod interp;
mod join_;
mod lappend_;
mod lassign;
mod ledit;
mod lfilter;
mod lindex;
mod linsert;
mod list_;
mod list_math_91;
mod llength;
mod lmap_;
mod load;
mod lpop;
mod lrange;
mod lremove;
mod lrepeat;
mod lreplace;
mod lreverse;
mod lsearch_;
mod lseq;
mod lset;
mod lsort_;
mod mathfunc_generated;
mod mathop_generated;
mod memory;
mod namespace_;
pub(crate) use namespace_::{fold_qualifiers, fold_tail};
mod nextto;
mod oo_abstract;
mod oo_callback;
mod oo_class;
mod oo_classvariable;
mod oo_configurable;
mod oo_copy;
mod oo_define;
pub use crate::definer::{
    TclOoPropertyKind, TclOoPropertyOption, resolve_tcloo_property_kind,
    resolve_tcloo_property_option,
};
mod oo_helpers;
mod oo_link;
mod oo_my;
mod oo_next;
mod oo_objdefine;
mod oo_object;
mod oo_self;
mod oo_singleton;
mod open_;
mod package_;
mod parray;
mod pid;
mod pkg__create;
mod prefix_;
mod proc_;
mod puts_;
mod pwd;
mod read_;
mod readfile;
mod regexp_;
mod registry_;
mod regsub_;
pub(crate) use regsub_::{fold_regsub, fold_regsub_versioned};
mod rename_;
mod return_;
mod scan_;
pub(crate) use scan_::fold_scan;
mod seek_;
mod set_;
mod socket_;
mod source_;
mod split_;
mod string_;
pub(crate) use string_::{
    fold_cat, fold_compare, fold_compare_versioned, fold_equal, fold_equal_versioned, fold_first,
    fold_index, fold_is, fold_last, fold_length, fold_match, fold_match_versioned, fold_range,
    fold_range_unanimous, fold_repeat, fold_repeat_versioned, fold_replace, fold_reverse,
    fold_string_map, fold_tolower, fold_totitle, fold_toupper, fold_trim, fold_trim_versioned,
    fold_trimleft, fold_trimleft_versioned, fold_trimright, fold_trimright_versioned,
};
pub use string_::{string_is_member_type, string_is_member_type_for_dialect};
mod subst_;
pub(crate) use subst_::fold_subst;
mod switch_;
mod tailcall_;
mod tcl__build_info;
mod tcl_findlibrary;
mod tcl_idna;
mod tcl_process;
mod tcl_unsupported_corotype;
mod tcl_unsupported_grapheme;
mod tcl_unsupported_representation;
mod tcl_zipfs;
mod tcllog;
mod tclpkgsetup;
mod tclpkgunknown;
mod tell_;
mod throw_;
mod time;
mod timer;
mod timerate;
mod trace;
mod try_;
mod unicode_;
mod unknown;
mod unload;
mod unset_;
mod update;
mod uplevel_;
mod upvar_;
mod variable_;
mod vwait;
mod while_;
mod writefile;
mod yield_;
mod yieldto;
mod zlib;

use crate::spec::CommandSpec;

/// Return all Tcl core command specifications.
// Flat declarative `vec![spec(), ...]` — splitting hurts
// readability for a one-shot table.
#[must_use]
pub fn tcl_command_specs() -> Vec<CommandSpec> {
    let mut specs = authored_tcl_command_specs();
    super::closed_evidence::apply("tcl", &mut specs);
    specs
}

/// The `tcl` rows as authored, before [`super::closed_evidence`] closes the
/// rows their C sources evidence.
pub(crate) fn authored_tcl_command_specs() -> Vec<CommandSpec> {
    let mut specs = tcl_specs_a_through_l();
    specs.extend(tcl_specs_m_through_z());
    // Jim's global `+ - * /` commands.
    specs.extend(jim_arithmetic::specs());
    // The `tcl::mathop` operator ensemble (every spelling).
    specs.extend(mathop_generated::specs());
    // The `tcl::mathfunc` math-function ensemble (both qualified spellings).
    specs.extend(mathfunc_generated::specs());
    // Standalone specs for `dict` subcommands that are also genuine,
    // separately-callable `::tcl::dict::<name>` commands.
    specs.extend(dict::qualified_specs());
    // Standalone specs for the `oo::Helpers` members under their qualified
    // spelling — real, separately-callable commands whose *bare* twins are
    // method-context-only.
    specs.extend(oo_helpers::qualified_specs());
    // Simple named commands not yet implemented. (`vec!` — the spec
    // table is past clippy's stack-array size threshold.)
    specs.extend(vec![
        auto_execok::spec(),
        auto_import::spec(),
        auto_load::spec(),
        auto_mkindex::spec(),
        auto_mkindex_old::spec(),
        auto_qualify::spec(),
        auto_reset::spec(),
        auto_load_index::spec(),
        tcllog::spec(),
        tclpkgsetup::spec(),
        tclpkgunknown::spec(),
        memory::spec(),
        nextto::spec(),
        pkg__create::spec(),
        pwd::spec(),
        tcl__build_info::spec(),
        tcl_findlibrary::spec(),
    ]);
    specs
}

/// `tcl` dialect specs for commands `a` through `l` (~half of the
/// table).  Split out from [`tcl_command_specs`] so neither half
/// trips clippy's `too_many_lines`.
fn tcl_specs_a_through_l() -> Vec<CommandSpec> {
    vec![
        after_::spec(),
        append_::spec(),
        apply::spec(),
        array_::spec(),
        binary_::spec(),
        break_::spec(),
        oo_callback::spec(),
        case_::spec(),
        catch_::spec(),
        catch_::legacy_spec(),
        catch_::jim_spec(),
        cd::spec(),
        chan_::spec(),
        clock_::spec(),
        clock_::parse_format_args_spec(),
        clock_::getenv_spec(),
        clock_::get_date_fields_spec(),
        close_::spec(),
        concat_::spec(),
        concat_::jim_spec(),
        const_::spec(),
        continue_::spec(),
        coroinject::spec(),
        coroprobe::spec(),
        coroutine::spec(),
        dict::spec(),
        encoding_::spec(),
        eof_::spec(),
        error_::spec(),
        error_::jim_spec(),
        eval_::spec(),
        exec_::spec(),
        exit_::spec(),
        expr_::spec(),
        expr_::jim_spec(),
        fblocked::spec(),
        fconfigure_::spec(),
        fcopy::spec(),
        file_::spec(),
        fileevent::spec(),
        flush_::spec(),
        for_::spec(),
        foreach_::spec(),
        foreachline::spec(),
        format_::spec(),
        fpclassify::spec(),
        gets_::spec(),
        glob_::spec(),
        global_::spec(),
        if_::spec(),
        incr_::spec(),
        info_jim::spec(),
        info_::spec(),
        interp::jim_spec(),
        interp::spec(),
        interp::init_auto_path_spec(),
        join_::spec(),
        lappend_::spec(),
        lappend_::jim_spec(),
        lassign::spec(),
        ledit::spec(),
        lfilter::spec(),
        list_math_91::divmod(),
        list_math_91::frexp(),
        list_math_91::modf(),
        list_math_91::remquo(),
        lindex::spec(),
        linsert::spec(),
        list_::spec(),
        llength::spec(),
        lmap_::spec(),
        load::spec(),
        jim_loop::spec(),
        lpop::spec(),
        lrange::spec(),
        lremove::spec(),
        lrepeat::spec(),
        lreplace::spec(),
        lreverse::spec(),
        lsearch_::spec(),
        lseq::spec(),
        lset::spec(),
        lsort_::spec(),
    ]
}

/// `tcl` dialect specs for commands `m` through `z`.  Sister of
/// [`tcl_specs_a_through_l`].
fn tcl_specs_m_through_z() -> Vec<CommandSpec> {
    vec![
        namespace_::jim_spec(),
        namespace_::spec(),
        oo_abstract::spec(),
        oo_class::spec(),
        oo_classvariable::spec(),
        oo_classvariable::spec_ooutil_86(),
        oo_configurable::spec(),
        oo_copy::spec(),
        oo_define::spec(),
        oo_link::spec(),
        oo_link::spec_ooutil_86(),
        oo_callback::mymethod_spec(),
        oo_callback::mymethod_spec_ooutil_86(),
        oo_my::spec(),
        oo_next::spec(),
        oo_objdefine::spec(),
        oo_object::spec(),
        oo_self::spec(),
        oo_singleton::spec(),
        open_::spec(),
        package_::jim_spec(),
        package_::spec(),
        parray::spec(),
        pid::spec(),
        prefix_::spec(),
        proc_::spec(),
        puts_::spec(),
        read_::spec(),
        readfile::spec(),
        regexp_::spec(),
        regexp_::jim_spec(),
        registry_::spec(),
        regsub_::spec(),
        rename_::spec(),
        alias_::spec(),
        exists_::spec(),
        return_::spec(),
        scan_::spec(),
        seek_::spec(),
        set_::spec(),
        socket_::spec(),
        source_::spec(),
        source_::jim_spec(),
        split_::spec(),
        string_::spec(),
        subst_::spec(),
        switch_::spec(),
        tailcall_::spec(),
        tcl_idna::spec(),
        tcl_idna::spec_qualified(),
        tcl_process::spec(),
        tcl_process::spec_qualified(),
        tcl_unsupported_corotype::spec(),
        tcl_unsupported_corotype::spec_qualified(),
        tcl_unsupported_grapheme::spec(),
        tcl_unsupported_grapheme::spec_qualified(),
        tcl_unsupported_representation::spec(),
        tcl_unsupported_representation::spec_qualified(),
        tcl_zipfs::spec(),
        tell_::spec(),
        throw_::spec(),
        time::spec(),
        timer::spec(),
        timerate::spec(),
        trace::spec(),
        try_::spec(),
        unknown::spec(),
        unload::spec(),
        unicode_::spec(),
        unset_::spec(),
        update::spec(),
        uplevel_::spec(),
        upvar_::spec(),
        variable_::spec(),
        vwait::spec(),
        while_::spec(),
        writefile::spec(),
        yield_::spec(),
        yieldto::spec(),
        zlib::spec(),
    ]
}

/// The `tcl` command surface.
pub static SURFACE: crate::Surface = crate::Surface {
    id: "tcl",
    label: "Tcl core",
    blurb: "The core interpreter's own commands, across the 8.4-9.1 ladder.",
    source_dir: "rust/tcl-registry/src/commands/tcl",
    specs: crate::SpecSource::Built(tcl_command_specs),
    placement: crate::Placement::Base,
    views: &[],
    hooks: &HOOKS,
    document_grammar: None,
    in_universe: true,
    on_install: None,
    cell: crate::SpecCell::new(),
};

#[cfg(test)]
mod tests {
    use crate::registry::CommandRegistry;

    const IR_ASSIGNMENT: &str = "lowered to an IR assignment, which carries its own write";
    const ARRAY_TARGET: &str = "writes an array, which a scalar read still raises on";
    const DICT_KEYS: &str = "writes a key variable only for a key the dictionary holds";
    const LINK: &str = "links a variable; it writes nothing at the call";
    const TRACE: &str = "registers or removes a trace; it writes nothing";
    const TK_LINK: &str =
        "links a variable to widget state; Tk writes it later, from the event loop";
    const LOOP_VAR: &str = "binds a loop variable, which empty input leaves unset";
    const UNMEASURED: &str = "writes only on some paths; not measured, so left conservative";

    /// Writers left deliberately without a class, so every consumer treats
    /// their target as possibly unset afterwards.
    const LEFT_POSSIBLY_UNSET: &[(&str, &str)] = &[
        ("set", IR_ASSIGNMENT),
        ("array default", ARRAY_TARGET),
        ("array set", ARRAY_TARGET),
        ("file stat", ARRAY_TARGET),
        ("file lstat", ARRAY_TARGET),
        ("dict update", DICT_KEYS),
        ("dict with", DICT_KEYS),
        ("namespace upvar", LINK),
        ("my variable", LINK),
        ("sharedvar", LINK),
        ("tie::tie", LINK),
        ("tie::untie", LINK),
        ("tcl_findLibrary", "writes a global, not the caller's local"),
        ("trace add", TRACE),
        ("trace remove", TRACE),
        ("trace variable", TRACE),
        ("trace vdelete", TRACE),
        ("vwait", "waits for a write; it writes nothing itself"),
        ("fileutil::foreachLine", LOOP_VAR),
        ("math::statistics::filter", LOOP_VAR),
        ("math::statistics::map", LOOP_VAR),
        ("math::statistics::samplescount", LOOP_VAR),
        ("struct::list filterfor", LOOP_VAR),
        ("struct::list foreachperm", LOOP_VAR),
        ("struct::list mapfor", LOOP_VAR),
        ("base32::core::define", UNMEASURED),
        ("base32::core::valid", UNMEASURED),
        ("fileutil::test", UNMEASURED),
        ("tcltest::normalizePath", UNMEASURED),
        (
            "thread::send",
            "the result variable is written when the script completes, later under -async",
        ),
        (
            "tsv::get",
            "the variable is written only when the element exists",
        ),
        ("button", TK_LINK),
        ("checkbutton", TK_LINK),
        ("entry", TK_LINK),
        ("label", TK_LINK),
        ("listbox", TK_LINK),
        ("menu add", TK_LINK),
        ("menu entryconfigure", TK_LINK),
        ("menu insert", TK_LINK),
        ("menubutton", TK_LINK),
        ("message", TK_LINK),
        ("radiobutton", TK_LINK),
        ("scale", TK_LINK),
        ("spinbox", TK_LINK),
        ("tk::button", TK_LINK),
        ("tk::checkbutton", TK_LINK),
        ("tk::entry", TK_LINK),
        ("tk::label", TK_LINK),
        ("tk::listbox", TK_LINK),
        ("tk::menubutton", TK_LINK),
        ("tk::message", TK_LINK),
        ("tk::radiobutton", TK_LINK),
        ("tk::scale", TK_LINK),
        ("tk::spinbox", TK_LINK),
        ("tk_getOpenFile", TK_LINK),
        ("tk_getSaveFile", TK_LINK),
        ("tk_optionMenu", TK_LINK),
        ("ttk::button", TK_LINK),
        ("ttk::checkbutton", TK_LINK),
        ("ttk::combobox", TK_LINK),
        ("ttk::entry", TK_LINK),
        ("ttk::label", TK_LINK),
        ("ttk::menubutton", TK_LINK),
        ("ttk::progressbar", TK_LINK),
        ("ttk::radiobutton", TK_LINK),
        ("ttk::scale", TK_LINK),
        ("ttk::spinbox", TK_LINK),
        ("ttk::toggleswitch", TK_LINK),
    ];

    fn unclassified_in(registry: &CommandRegistry, out: &mut Vec<String>) {
        for name in registry.command_names() {
            for spec in registry.specs(name) {
                out.extend(spec.unclassified_variable_writers());
            }
        }
    }

    /// Every native `VarWrite` position — core Tcl, the packages the default
    /// registry folds in, and each dialect's own commands — says how it
    /// writes its target ([`crate::spec::VARIABLE_WRITE_CLASSES`]) or is
    /// listed above with the reason it is left possibly unset.
    #[test]
    fn every_native_variable_writer_says_how_it_writes() {
        let mut unclassified = Vec::new();
        unclassified_in(&CommandRegistry::build_default(), &mut unclassified);
        for dialect in ["tcl8.4", "tcl9.0", "f5-irules", "f5-iapps"] {
            unclassified_in(
                crate::model::ingress::static_context_for(dialect).commands(),
                &mut unclassified,
            );
        }
        unclassified.sort();
        unclassified.dedup();
        let mut expected: Vec<String> = LEFT_POSSIBLY_UNSET
            .iter()
            .map(|(name, _)| (*name).to_owned())
            .collect();
        expected.sort();
        assert_eq!(
            unclassified, expected,
            "a native `VarWrite` position needs a write class \
             (`UNCONDITIONAL_VARIABLE_WRITE`, `CONDITIONAL_VARIABLE_WRITE`, …) or an entry \
             with its reason in `LEFT_POSSIBLY_UNSET`"
        );
    }
}
