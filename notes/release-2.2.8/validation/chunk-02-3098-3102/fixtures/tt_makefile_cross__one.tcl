package require tcltest
namespace import ::tcltest::test
test t1 {d} -setup {set f [::tcltest::makeFile hello f3112.txt]} -body {}
test t2 {d} -body {::tcltest::viewFile f3112.txt; puts $f} -cleanup {::tcltest::removeFile f3112.txt}
