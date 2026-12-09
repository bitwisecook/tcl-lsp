package require tcltest
namespace import ::tcltest::test
interp alias {} test {} format
namespace forget test
puts [catch {namespace origin test} m]:$m
puts [test %s ok]
