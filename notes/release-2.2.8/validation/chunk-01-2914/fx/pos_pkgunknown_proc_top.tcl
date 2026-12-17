catch {package require NoSuchPkgXyz}
proc Make {args} {return obj}
set q [Make new]
puts $absent
