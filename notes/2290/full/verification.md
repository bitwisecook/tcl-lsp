# Exact Tclmeasure execution

The report links to moving source. The historical source at Tclmeasure commit d1b9c601ac1c1bcd4f2f7ed51b117f52e75c08c3 matches the captured report file by SHA256. Build the 0.9 extension from that commit with its bundled configure script and the manifest-pinned Tcl 9.0.5 build directory. The configure and make receipts record the actual directories and compiler invocation. Use real argparse 0.61 from its historical commit 139d695c9012ebd79e21798b5c8041fef64e8358 and tcllib 2.0 textutil. The C extension uses Tcl's normal C stubs API.

Run the pinned interpreter with `proof.tcl` and the real shared library path. The execution trace records the actual C commands reached from the reported lines. The find procedure reaches the path through line 364 and returns 1.5. The min and max controls reach the command at line 501 and return 0.0 and 3.0. All catch statuses and the interpreter process exit are zero. Stderr is empty.

The same source fails to build against the pinned 8.6.18 interpreters' C headers. It requires Tcl_CreateObjCommand2 and Tcl_ObjCmdProc2 from Tcl 9. The Tcl 8.6 version of the analyzer still reports both reads in the archived data. The reduced Tcl-only guard exercises all five pinned interpreters.
