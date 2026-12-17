set s {set zz 1}
eval $s
proc Impl {args} {return obj}
interp alias {} Make {} Impl
set q [Make new]
puts $absent
