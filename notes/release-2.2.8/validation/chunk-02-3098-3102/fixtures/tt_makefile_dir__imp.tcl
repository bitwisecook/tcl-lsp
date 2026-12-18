package require tcltest
namespace import ::tcltest::*
set d [makeFile {} d3112.txt]
test t1 {d} -body {file exists $d} -result 1
removeFile d3112.txt
