package require tcltest
namespace import ::tcltest::*
test t1 {d} -setup {set f [makeFile hello f3112.txt]} -body {viewFile f3112.txt} -cleanup {removeFile f3112.txt; puts $f} -result hello
