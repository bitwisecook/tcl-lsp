package require tcltest
namespace import ::tcltest::*
set f [makeFile hello f3112.txt]
test t1 {d} -body {viewFile f3112.txt} -result hello
removeFile f3112.txt
