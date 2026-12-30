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
const STATIC_DISPLAY: tcl_registry::source_navigation::StaticDisplayRecipe =
    tcl_registry::source_navigation::StaticDisplayRecipe {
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

mod closed_evidence;
mod grammar;
mod hooks;
pub mod value_transfer;
pub(crate) use hooks::HOOKS;

mod after_;
mod append_;
mod apply;
mod array_;
mod authored_math_functions;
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
mod channel_options;
mod channel_protocols;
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
mod exit_;
mod expr_;
mod fblocked;
mod fconfigure_;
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
pub use tcl_registry::native_tcloo_info::InfoOoEnsembleKind;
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
mod literal_folds;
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
mod mathfunc;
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
mod private_namespaces;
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
mod subst_;
pub(crate) use subst_::fold_subst;
mod switch_;
mod tailcall_;
mod tcl__build_info;
mod tcl_findlibrary;
mod tcl_idna;
mod tcl_process;
mod tcl_registry_command;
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

use tcl_registry::spec::CommandSpec;

/// Tcl command constructors reused by Jim's related rows.
pub mod jim_base {
    pub use super::catch_::spec as catch;
    pub use super::concat_::spec as concat;
    pub use super::error_::spec as error;
    pub use super::expr_::spec as expr;
    pub use super::interp::spec as interp;
    pub use super::lappend_::spec as lappend;
    pub use super::namespace_::spec as namespace;
    pub use super::package_::{forget_transitions, package_descriptor, package_transition};
    pub use super::regexp_::spec as regexp;
    pub use super::source_::spec as source;
}

/// Return all Tcl core command specifications.
// Flat declarative `vec![spec(), ...]` — splitting hurts
// readability for a one-shot table.
#[must_use]
pub fn tcl_command_specs() -> Vec<CommandSpec> {
    let mut specs = authored_tcl_command_specs();
    tcl_registry::closed_evidence::apply(closed_evidence::CLOSED, &mut specs);
    specs
}

/// The `tcl` rows as authored, before [`tcl_registry::closed_evidence`] closes the
/// rows their C sources evidence.
pub(crate) fn authored_tcl_command_specs() -> Vec<CommandSpec> {
    let mut specs = tcl_specs_a_through_l();
    specs.extend(tcl_specs_m_through_z());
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
        cd::spec(),
        chan_::spec(),
        clock_::spec(),
        clock_::parse_format_args_spec(),
        clock_::getenv_spec(),
        clock_::get_date_fields_spec(),
        clock_::get_date_fields_zone_spec(),
        clock_::safe_catch_spec(),
        clock_::convert_local_to_utc_spec(),
        clock_::convert_local_to_utc_legacy_spec(),
        clock_::julian_day_from_era_year_month_day_spec(),
        clock_::julian_day_from_era_year_week_day_spec(),
        clock_::oldscan_spec(),
        close_::spec(),
        concat_::spec(),
        const_::spec(),
        continue_::spec(),
        coroinject::spec(),
        coroprobe::spec(),
        coroutine::spec(),
        dict::spec(),
        encoding_::spec(),
        eof_::spec(),
        error_::spec(),
        eval_::spec(),
        exec_::spec(),
        exit_::spec(),
        expr_::spec(),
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
        info_::spec(),
        interp::spec(),
        interp::init_auto_path_spec(),
        join_::spec(),
        lappend_::spec(),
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
        namespace_::spec(),
        oo_abstract::spec(),
        oo_class::spec(),
        oo_classvariable::spec(),
        oo_configurable::spec(),
        oo_copy::spec(),
        oo_define::spec(),
        oo_link::spec(),
        oo_callback::mymethod_spec(),
        oo_my::spec(),
        oo_next::spec(),
        oo_objdefine::spec(),
        oo_object::spec(),
        oo_self::spec(),
        oo_singleton::spec(),
        open_::spec(),
        package_::spec(),
        parray::spec(),
        pid::spec(),
        prefix_::spec(),
        proc_::spec(),
        puts_::spec(),
        read_::spec(),
        readfile::spec(),
        regexp_::spec(),
        registry_::spec(),
        regsub_::spec(),
        rename_::spec(),
        return_::spec(),
        scan_::spec(),
        seek_::spec(),
        set_::spec(),
        socket_::spec(),
        source_::spec(),
        split_::spec(),
        string_::spec(),
        subst_::spec(),
        switch_::spec(),
        tailcall_::spec(),
        tcl_idna::spec(),
        tcl_idna::spec_qualified(),
        tcl_process::spec(),
        tcl_process::spec_qualified(),
        tcl_registry_command::spec(),
        tcl_registry_command::spec_qualified(),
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
pub static SURFACE: tcl_registry::Surface = tcl_registry::Surface {
    id: "tcl",
    label: "Tcl core",
    blurb: "The core interpreter's own commands, across the 8.4-9.1 ladder.",
    source_dir: "rust/tcl-dialect-tcl/src",
    specs: tcl_registry::SpecSource::Built(tcl_command_specs),
    placement: tcl_registry::Placement::Base,
    views: &[],
    hooks: &HOOKS,
    document_grammar: None,
    in_universe: true,
    on_install: None,
    cell: tcl_registry::SpecCell::new(),
};

#[cfg(test)]
fn install_test_surface() {
    tcl_registry::testing::install!(&SURFACE);
}

#[cfg(test)]
fn test_profile(name: &str) -> &'static tcl_dialect::DialectProfile {
    tcl_registry::model::ingress::resolve_known_environment(name)
        .expect("native fixture requires a known provider environment")
        .unit_profile()
}
