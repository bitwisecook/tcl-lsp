package require tcltest
namespace import ::tcltest::*
set l {}
test a {d} -body {lappend l 1}
test b[llength $l] {d} -body {}
