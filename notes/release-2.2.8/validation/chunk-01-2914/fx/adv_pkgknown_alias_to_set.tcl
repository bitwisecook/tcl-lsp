package require tcltest
interp alias {} Mk {} set absent 1
Mk
puts $absent
