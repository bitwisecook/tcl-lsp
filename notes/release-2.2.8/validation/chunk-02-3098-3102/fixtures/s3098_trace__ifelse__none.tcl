proc Lazy {a b c} {set ::absent 1}
proc Make {} {trace add variable ::absent read Lazy}
if {[llength $::argv] > 5} {set absent 0} else {Make}
puts $absent
