namespace eval n {}
proc ::h {} {return 1}
rename ::h ::n::h
::h
