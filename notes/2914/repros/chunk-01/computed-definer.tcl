rename proc ::saved
interp alias {} [string trim { proc }] {} ::saved
proc Make {args} {return obj}
set q [Make new]
puts $absent
