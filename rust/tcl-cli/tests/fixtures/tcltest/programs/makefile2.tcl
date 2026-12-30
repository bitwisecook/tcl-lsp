package require tcltest
namespace import ::tcltest::*
set f [makeFile {puts hi} foo.tcl]
source $f
removeFile foo.tcl
