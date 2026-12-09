package require tcltest
proc test args {return local}
rename test other
puts [catch {namespace import ::tcltest::test} m]:$m
puts [namespace origin test]
namespace import ::tcltest::test
rename test t2
namespace forget test
puts [catch {namespace origin t2} m]:$m
