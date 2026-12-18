package require tcltest
::tcltest::test a {d} -body {set n 1}
::tcltest::test b {d} -body {puts $n}
::tcltest::test c {d} -body {puts $n}
