package require tcltest
proc Make {f} {if {$f} {uplevel 1 {set absent 1}}}
Make 0
puts $absent
