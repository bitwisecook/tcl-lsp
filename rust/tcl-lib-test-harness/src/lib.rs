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

mod testaccessproc;
mod testalarm;
mod testapplylambda;
mod testappverifierpresent;
mod testasync;
mod testbigdata;
mod testbignumobj;
mod testbooleanobj;
mod testbumpinterpepoch;
mod testbytestring;
mod testchancreate;
mod testchannel;
mod testchannelevent;
mod testchmod;
mod testcmdinfo;
mod testcmdobj2;
mod testcmdtoken;
mod testcmdtrace;
mod testconcatobj;
mod testconvertobj;
mod testcpuid;
mod testcreatecommand;
mod testdcall;
mod testdel;
mod testdelassocdata;
mod testdoubledigits;
mod testdoubleobj;
mod testdstring;
mod testencoding;
mod testevalex;
mod testevalobjv;
mod testevent;
mod testexithandler;
mod testexitmainloop;
mod testexprdouble;
mod testexprdoubleobj;
mod testexprlong;
mod testexprlongobj;
mod testexprparser;
mod testexprstring;
mod testfevent;
mod testfile;
mod testfilehandler;
mod testfilelink;
mod testfilesystem;
mod testfilewait;
mod testfindexecutable;
mod testfindfirst;
mod testfindlast;
mod testfork;
mod testfstildeexpand;
mod testgetassocdata;
mod testgetdefenc;
mod testgetindexfromobjstruct;
mod testgetint;
mod testgetintforindex;
mod testgetopenfile;
mod testgetplatform;
mod testgetunichar;
mod testgetvarfullname;
mod testgotsig;
mod testhandlecount;
mod testhashsystemhash;
mod testindexobj;
mod testinterpdelete;
mod testinterpresolver;
mod testintobj;
mod testisempty;
mod testlink;
mod testlinkarray;
mod testlistapi;
mod testlistobj;
mod testlistrep;
mod testlocale;
mod testlongsize;
mod testlutil;
mod testmainthread;
mod testmsb;
mod testnrelevels;
mod testnreunwind;
mod testnumutfchars;
mod testobj;
mod testopenfilechannelproc;
mod testpanic;
mod testparseargs;
mod testparser;
mod testparsevar;
mod testparsevarname;
mod testpostinit;
mod testpreferstable;
mod testprint;
mod testpurebytesobj;
mod testregexp;
mod testreturn;
mod testsaveresult;
mod testservicemode;
mod testset2;
mod testsetassocdata;
mod testsetbytearraylength;
mod testsetdefenc;
mod testseterr;
mod testseterrorcode;
mod testsetmainloop;
mod testsetnoerr;
mod testsetobjerrorcode;
mod testsetplatform;
mod testsimplefilesystem;
mod testsize;
mod testsocket;
mod teststaticlibrary;
mod teststaticpkg;
mod teststatproc;
mod teststringbytes;
mod teststringobj;
mod testtranslatefilename;
mod testuniclass;
mod testupvar;
mod testutfnext;
mod testutfprev;
mod testutftonormalized;
mod testutftonormalizeddstring;
mod testwrongnumargs;

use tcl_registry::spec::CommandSpec;

/// Return the command specifications for this surface.
#[must_use]
pub fn command_specs() -> Vec<CommandSpec> {
    let mut specs = Vec::new();
    specs.push(testaccessproc::spec());
    specs.push(testalarm::spec());
    specs.push(testapplylambda::spec());
    specs.push(testappverifierpresent::spec());
    specs.push(testasync::spec());
    specs.push(testbigdata::spec());
    specs.push(testbignumobj::spec());
    specs.push(testbooleanobj::spec());
    specs.push(testbumpinterpepoch::spec());
    specs.push(testbytestring::spec());
    specs.push(testchancreate::spec());
    specs.push(testchannel::spec());
    specs.push(testchannelevent::spec());
    specs.push(testchmod::spec());
    specs.push(testcmdinfo::spec());
    specs.push(testcmdobj2::spec());
    specs.push(testcmdtoken::spec());
    specs.push(testcmdtrace::spec());
    specs.push(testconcatobj::spec());
    specs.push(testconvertobj::spec());
    specs.push(testcpuid::spec());
    specs.push(testcreatecommand::spec());
    specs.push(testdcall::spec());
    specs.push(testdel::spec());
    specs.push(testdelassocdata::spec());
    specs.push(testdoubledigits::spec());
    specs.push(testdoubleobj::spec());
    specs.push(testdstring::spec());
    specs.push(testencoding::spec());
    specs.push(testevalex::spec());
    specs.push(testevalobjv::spec());
    specs.push(testevent::spec());
    specs.push(testexithandler::spec());
    specs.push(testexitmainloop::spec());
    specs.push(testexprdouble::spec());
    specs.push(testexprdoubleobj::spec());
    specs.push(testexprlong::spec());
    specs.push(testexprlongobj::spec());
    specs.push(testexprparser::spec());
    specs.push(testexprstring::spec());
    specs.push(testfevent::spec());
    specs.push(testfile::spec());
    specs.push(testfilehandler::spec());
    specs.push(testfilelink::spec());
    specs.push(testfilesystem::spec());
    specs.push(testfilewait::spec());
    specs.push(testfindexecutable::spec());
    specs.push(testfindfirst::spec());
    specs.push(testfindlast::spec());
    specs.push(testfork::spec());
    specs.push(testfstildeexpand::spec());
    specs.push(testgetassocdata::spec());
    specs.push(testgetdefenc::spec());
    specs.push(testgetindexfromobjstruct::spec());
    specs.push(testgetint::spec());
    specs.push(testgetintforindex::spec());
    specs.push(testgetopenfile::spec());
    specs.push(testgetplatform::spec());
    specs.push(testgetunichar::spec());
    specs.push(testgetvarfullname::spec());
    specs.push(testgotsig::spec());
    specs.push(testhandlecount::spec());
    specs.push(testhashsystemhash::spec());
    specs.push(testindexobj::spec());
    specs.push(testinterpdelete::spec());
    specs.push(testinterpresolver::spec());
    specs.push(testintobj::spec());
    specs.push(testisempty::spec());
    specs.push(testlink::spec());
    specs.push(testlinkarray::spec());
    specs.push(testlistapi::spec());
    specs.push(testlistobj::spec());
    specs.push(testlistrep::spec());
    specs.push(testlocale::spec());
    specs.push(testlongsize::spec());
    specs.push(testlutil::spec());
    specs.push(testmainthread::spec());
    specs.push(testmsb::spec());
    specs.push(testnrelevels::spec());
    specs.push(testnreunwind::spec());
    specs.push(testnumutfchars::spec());
    specs.push(testobj::spec());
    specs.push(testopenfilechannelproc::spec());
    specs.push(testpanic::spec());
    specs.push(testparseargs::spec());
    specs.push(testparser::spec());
    specs.push(testparsevar::spec());
    specs.push(testparsevarname::spec());
    specs.push(testpostinit::spec());
    specs.push(testpreferstable::spec());
    specs.push(testprint::spec());
    specs.push(testpurebytesobj::spec());
    specs.push(testregexp::spec());
    specs.push(testreturn::spec());
    specs.push(testsaveresult::spec());
    specs.push(testservicemode::spec());
    specs.push(testset2::spec());
    specs.push(testsetassocdata::spec());
    specs.push(testsetbytearraylength::spec());
    specs.push(testsetdefenc::spec());
    specs.push(testseterr::spec());
    specs.push(testseterrorcode::spec());
    specs.push(testsetmainloop::spec());
    specs.push(testsetnoerr::spec());
    specs.push(testsetobjerrorcode::spec());
    specs.push(testsetplatform::spec());
    specs.push(testsimplefilesystem::spec());
    specs.push(testsize::spec());
    specs.push(testsocket::spec());
    specs.push(teststaticlibrary::spec());
    specs.push(teststaticpkg::spec());
    specs.push(teststatproc::spec());
    specs.push(teststringbytes::spec());
    specs.push(teststringobj::spec());
    specs.push(testtranslatefilename::spec());
    specs.push(testuniclass::spec());
    specs.push(testupvar::spec());
    specs.push(testutfnext::spec());
    specs.push(testutfprev::spec());
    specs.push(testutftonormalized::spec());
    specs.push(testutftonormalizeddstring::spec());
    specs.push(testwrongnumargs::spec());
    specs
}

/// The bundled library surface.
pub static SURFACE: tcl_registry::Surface = tcl_registry::Surface {
    id: "test-harness",
    label: "Tcl test-harness",
    blurb: "Commands shipped with Tcl.",
    source_dir: "rust/tcl-lib-test-harness/src",
    specs: tcl_registry::SpecSource::Built(command_specs),
    placement: tcl_registry::Placement::Base,
    views: &[],
    hooks: &tcl_registry::HookTable::EMPTY,
    document_grammar: None,
    in_universe: true,
    on_install: None,
    cell: tcl_registry::SpecCell::new(),
};
