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

//! Tcl bundled library command specifications.

#[path = "tcltest__bytestring.rs"]
mod tcltest_bytestring;
#[path = "tcltest__cleanuptests.rs"]
mod tcltest_cleanuptests;
#[path = "tcltest__configure.rs"]
mod tcltest_configure;
#[path = "tcltest__custommatch.rs"]
mod tcltest_custommatch;
#[path = "tcltest__debug.rs"]
mod tcltest_debug;
#[path = "tcltest__errorchannel.rs"]
mod tcltest_errorchannel;
#[path = "tcltest__errorfile.rs"]
mod tcltest_errorfile;
#[path = "tcltest__getmatchingfiles.rs"]
mod tcltest_getmatchingfiles;
#[path = "tcltest__interpreter.rs"]
mod tcltest_interpreter;
#[path = "tcltest__limitconstraints.rs"]
mod tcltest_limitconstraints;
#[path = "tcltest__loadfile.rs"]
mod tcltest_loadfile;
#[path = "tcltest__loadscript.rs"]
mod tcltest_loadscript;
#[path = "tcltest__loadtestedcommands.rs"]
mod tcltest_loadtestedcommands;
#[path = "tcltest__mainthread.rs"]
mod tcltest_mainthread;
#[path = "tcltest__makedirectory.rs"]
mod tcltest_makedirectory;
#[path = "tcltest__makefile.rs"]
mod tcltest_makefile;
#[path = "tcltest__match.rs"]
mod tcltest_match;
#[path = "tcltest__matchdirectories.rs"]
mod tcltest_matchdirectories;
#[path = "tcltest__matchfiles.rs"]
mod tcltest_matchfiles;
#[path = "tcltest__normalizemsg.rs"]
mod tcltest_normalizemsg;
#[path = "tcltest__normalizepath.rs"]
mod tcltest_normalizepath;
#[path = "tcltest__outputchannel.rs"]
mod tcltest_outputchannel;
#[path = "tcltest__outputfile.rs"]
mod tcltest_outputfile;
#[path = "tcltest__preservecore.rs"]
mod tcltest_preservecore;
#[path = "tcltest__removedirectory.rs"]
mod tcltest_removedirectory;
#[path = "tcltest__removefile.rs"]
mod tcltest_removefile;
#[path = "tcltest__restorestate.rs"]
mod tcltest_restorestate;
#[path = "tcltest__runalltests.rs"]
mod tcltest_runalltests;
#[path = "tcltest__savestate.rs"]
mod tcltest_savestate;
#[path = "tcltest__singleprocess.rs"]
mod tcltest_singleprocess;
#[path = "tcltest__skip.rs"]
mod tcltest_skip;
#[path = "tcltest__skipdirectories.rs"]
mod tcltest_skipdirectories;
#[path = "tcltest__skipfiles.rs"]
mod tcltest_skipfiles;
#[path = "tcltest__temporarydirectory.rs"]
mod tcltest_temporarydirectory;
#[path = "tcltest__test.rs"]
mod tcltest_test;
#[path = "tcltest__testconstraint.rs"]
mod tcltest_testconstraint;
#[path = "tcltest__testsdirectory.rs"]
mod tcltest_testsdirectory;
#[path = "tcltest__threadreap.rs"]
mod tcltest_threadreap;
#[path = "tcltest__verbose.rs"]
mod tcltest_verbose;
#[path = "tcltest__viewfile.rs"]
mod tcltest_viewfile;
#[path = "tcltest__workingdirectory.rs"]
mod tcltest_workingdirectory;

use tcl_registry::spec::CommandSpec;

/// Return the command specifications for this surface.
#[must_use]
pub fn command_specs() -> Vec<CommandSpec> {
    let mut specs = Vec::new();
    specs.push(tcltest_bytestring::spec());
    specs.push(tcltest_cleanuptests::spec());
    specs.push(tcltest_configure::spec());
    specs.push(tcltest_custommatch::spec());
    specs.push(tcltest_debug::spec());
    specs.push(tcltest_errorchannel::spec());
    specs.push(tcltest_errorfile::spec());
    specs.push(tcltest_getmatchingfiles::spec());
    specs.push(tcltest_interpreter::spec());
    specs.push(tcltest_limitconstraints::spec());
    specs.push(tcltest_loadfile::spec());
    specs.push(tcltest_loadscript::spec());
    specs.push(tcltest_loadtestedcommands::spec());
    specs.push(tcltest_mainthread::spec());
    specs.push(tcltest_makedirectory::spec());
    specs.push(tcltest_makefile::spec());
    specs.push(tcltest_match::spec());
    specs.push(tcltest_matchdirectories::spec());
    specs.push(tcltest_matchfiles::spec());
    specs.push(tcltest_normalizemsg::spec());
    specs.push(tcltest_normalizepath::spec());
    specs.push(tcltest_outputchannel::spec());
    specs.push(tcltest_outputfile::spec());
    specs.push(tcltest_preservecore::spec());
    specs.push(tcltest_removedirectory::spec());
    specs.push(tcltest_removefile::spec());
    specs.push(tcltest_restorestate::spec());
    specs.push(tcltest_runalltests::spec());
    specs.push(tcltest_savestate::spec());
    specs.push(tcltest_singleprocess::spec());
    specs.push(tcltest_skip::spec());
    specs.push(tcltest_skipdirectories::spec());
    specs.push(tcltest_skipfiles::spec());
    specs.push(tcltest_temporarydirectory::spec());
    specs.push(tcltest_test::spec());
    specs.push(tcltest_testconstraint::spec());
    specs.push(tcltest_testsdirectory::spec());
    specs.push(tcltest_threadreap::spec());
    specs.push(tcltest_verbose::spec());
    specs.push(tcltest_viewfile::spec());
    specs.push(tcltest_workingdirectory::spec());
    specs
}

/// The bundled library surface.
pub static SURFACE: tcl_registry::Surface = tcl_registry::Surface {
    id: "tcltest",
    label: "Tcl tcltest",
    blurb: "Commands shipped with Tcl.",
    source_dir: "rust/tcl-lib-tcltest/src",
    specs: tcl_registry::SpecSource::Built(command_specs),
    placement: tcl_registry::Placement::Base,
    views: &[],
    hooks: &tcl_registry::HookTable::EMPTY,
    document_grammar: None,
    in_universe: true,
    on_install: None,
    cell: tcl_registry::SpecCell::new(),
};
