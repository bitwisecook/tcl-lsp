set s {set zz 1}
eval $s
proc Make {args} {return obj}
set q [Make new]
puts $absent
