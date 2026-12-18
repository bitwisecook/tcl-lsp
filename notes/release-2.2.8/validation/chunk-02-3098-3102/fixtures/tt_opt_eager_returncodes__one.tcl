package require tcltest
namespace import ::tcltest::test
set rc error
test t1 {d} -body {error x} -returnCodes $rc -result x
