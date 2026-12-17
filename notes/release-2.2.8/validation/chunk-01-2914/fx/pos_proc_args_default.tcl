package require tcltest
proc Make {{a 1} args} {return $a}
proc run {} {Make; puts $absent}
run
