package require tcltest
proc test args {return local}
rename test {}
puts [catch {namespace import ::tcltest::test} m]:$m
puts [namespace origin test]
