package require tcltest
::tcltest::test t1 {d} -setup {set f [::tcltest::makeFile hello f3112.txt]} -body {}
::tcltest::test t2 {d} -body {::tcltest::viewFile f3112.txt; puts $f} -cleanup {::tcltest::removeFile f3112.txt}
