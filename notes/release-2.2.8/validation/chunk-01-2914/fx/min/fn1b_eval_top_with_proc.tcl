set s {set zz 1}
eval $s
proc Make {args} {return obj}
Make new
puts $absent
