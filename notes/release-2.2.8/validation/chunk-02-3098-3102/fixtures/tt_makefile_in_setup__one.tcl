package require tcltest
namespace import ::tcltest::test
test t1 {d} -setup {set f [::tcltest::makeFile hello f3112.txt]} -body {::tcltest::viewFile f3112.txt} -cleanup {::tcltest::removeFile f3112.txt; puts $f} -result hello
