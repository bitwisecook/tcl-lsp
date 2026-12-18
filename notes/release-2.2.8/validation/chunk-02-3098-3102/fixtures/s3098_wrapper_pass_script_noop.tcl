package require tcltest
proc Run {script} {uplevel 1 $script}
Run {set other 1}
puts $absent
