package require tcltest
set rc error
::tcltest::test t1 {d} -body {error x} -returnCodes $rc -result x
