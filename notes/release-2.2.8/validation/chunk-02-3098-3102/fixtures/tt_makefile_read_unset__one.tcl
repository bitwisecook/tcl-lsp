package require tcltest
namespace import ::tcltest::test
set f [::tcltest::makeFile hello f3112.txt]
test t1 {d} -body {::tcltest::viewFile $g} -result hello
::tcltest::removeFile f3112.txt
