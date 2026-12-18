package require tcltest
set l {}
::tcltest::test a {d} -body {lappend l 1}
::tcltest::test b[llength $l] {d} -body {}
