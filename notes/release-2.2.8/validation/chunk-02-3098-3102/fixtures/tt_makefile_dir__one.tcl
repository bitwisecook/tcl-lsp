package require tcltest
namespace import ::tcltest::test
set d [::tcltest::makeFile {} d3112.txt]
test t1 {d} -body {file exists $d} -result 1
::tcltest::removeFile d3112.txt
