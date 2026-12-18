package require tcltest
namespace import ::tcltest::*
set rc error
test t1 {d} -body {error x} -returnCodes $rc -result x
