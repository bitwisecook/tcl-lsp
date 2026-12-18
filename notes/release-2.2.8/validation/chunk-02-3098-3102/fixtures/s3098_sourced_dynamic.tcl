package require tcltest
proc Make {f} {source $f}
Make /nonexistent3112
puts $absent
