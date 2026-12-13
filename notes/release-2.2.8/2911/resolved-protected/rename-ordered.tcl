puts [eval {interp create child}]
rename eval run
puts [run {interp delete child}]
puts [interp eval child {set x 1}]
