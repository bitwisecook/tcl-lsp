catch {package require NoSuchPkgXyz}
proc Impl {args} {return obj}
interp alias {} Make {} Impl
set q [Make new]
puts $absent
