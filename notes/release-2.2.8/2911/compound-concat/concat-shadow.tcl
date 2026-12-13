proc eval {args} {return {}}
puts [eval {interp create} child; interp eval child {set x 1}]
