package require tcltest
proc Run {script} {uplevel 1 $script}
Run {set absent 1}
puts $absent
