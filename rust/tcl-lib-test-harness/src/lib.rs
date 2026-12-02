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
    let mut specs = vec![
        testaccessproc::spec(),
        testalarm::spec(),
        testapplylambda::spec(),
        testappverifierpresent::spec(),
        testasync::spec(),
        testbigdata::spec(),
        testbignumobj::spec(),
        testbooleanobj::spec(),
        testbumpinterpepoch::spec(),
        testbytestring::spec(),
        testchancreate::spec(),
        testchannel::spec(),
        testchannelevent::spec(),
        testchmod::spec(),
        testcmdinfo::spec(),
        testcmdobj2::spec(),
        testcmdtoken::spec(),
        testcmdtrace::spec(),
        testconcatobj::spec(),
        testconvertobj::spec(),
        testcpuid::spec(),
        testcreatecommand::spec(),
        testdcall::spec(),
        testdel::spec(),
        testdelassocdata::spec(),
        testdoubledigits::spec(),
        testdoubleobj::spec(),
        testdstring::spec(),
        testencoding::spec(),
        testevalex::spec(),
        testevalobjv::spec(),
        testevent::spec(),
        testexithandler::spec(),
        testexitmainloop::spec(),
        testexprdouble::spec(),
        testexprdoubleobj::spec(),
        testexprlong::spec(),
        testexprlongobj::spec(),
        testexprparser::spec(),
        testexprstring::spec(),
        testfevent::spec(),
        testfile::spec(),
        testfilehandler::spec(),
        testfilelink::spec(),
        testfilesystem::spec(),
        testfilewait::spec(),
        testfindexecutable::spec(),
        testfindfirst::spec(),
        testfindlast::spec(),
        testfork::spec(),
        testfstildeexpand::spec(),
        testgetassocdata::spec(),
        testgetdefenc::spec(),
        testgetindexfromobjstruct::spec(),
        testgetint::spec(),
        testgetintforindex::spec(),
        testgetopenfile::spec(),
        testgetplatform::spec(),
        testgetunichar::spec(),
        testgetvarfullname::spec(),
    ];
    specs.extend(remaining_command_specs());
    specs
}

fn remaining_command_specs() -> Vec<CommandSpec> {
    vec![
        testgotsig::spec(),
        testhandlecount::spec(),
        testhashsystemhash::spec(),
        testindexobj::spec(),
        testinterpdelete::spec(),
        testinterpresolver::spec(),
        testintobj::spec(),
        testisempty::spec(),
        testlink::spec(),
        testlinkarray::spec(),
        testlistapi::spec(),
        testlistobj::spec(),
        testlistrep::spec(),
        testlocale::spec(),
        testlongsize::spec(),
        testlutil::spec(),
        testmainthread::spec(),
        testmsb::spec(),
        testnrelevels::spec(),
        testnreunwind::spec(),
        testnumutfchars::spec(),
        testobj::spec(),
        testopenfilechannelproc::spec(),
        testpanic::spec(),
        testparseargs::spec(),
        testparser::spec(),
        testparsevar::spec(),
        testparsevarname::spec(),
        testpostinit::spec(),
        testpreferstable::spec(),
        testprint::spec(),
        testpurebytesobj::spec(),
        testregexp::spec(),
        testreturn::spec(),
        testsaveresult::spec(),
        testservicemode::spec(),
        testset2::spec(),
        testsetassocdata::spec(),
        testsetbytearraylength::spec(),
        testsetdefenc::spec(),
        testseterr::spec(),
        testseterrorcode::spec(),
        testsetmainloop::spec(),
        testsetnoerr::spec(),
        testsetobjerrorcode::spec(),
        testsetplatform::spec(),
        testsimplefilesystem::spec(),
        testsize::spec(),
        testsocket::spec(),
        teststaticlibrary::spec(),
        teststaticpkg::spec(),
        teststatproc::spec(),
        teststringbytes::spec(),
        teststringobj::spec(),
        testtranslatefilename::spec(),
        testuniclass::spec(),
        testupvar::spec(),
        testutfnext::spec(),
        testutfprev::spec(),
        testutftonormalized::spec(),
        testutftonormalizeddstring::spec(),
        testwrongnumargs::spec(),
    ]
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
