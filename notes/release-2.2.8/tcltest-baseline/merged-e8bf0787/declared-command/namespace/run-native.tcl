namespace eval ::n {}
proc ::n::fill {out} {uplevel 1 [list set $out 2]}
set fixture [lindex $argv 0]
set argv {}
set argc 0
source $fixture
