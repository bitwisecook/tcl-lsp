# oracle.tcl CASE : run CASE under tcltest with a stub Mpfit; print each test's outcome
set case [lindex $argv 0]
set argv {}
package require tcltest
proc Mpfit {args} {return obj}
::tcltest::testConstraint isInterface 1
::tcltest::testConstraint isMpfit 1
::tcltest::configure -verbose {pass body error}
source $case
::tcltest::cleanupTests
