package require tcltest
namespace import ::tcltest::*
test t1 {d} -setup {set f [makeFile hello f3112.txt]} -body {}
test t2 {d} -body {viewFile f3112.txt; puts $f} -cleanup {removeFile f3112.txt}
