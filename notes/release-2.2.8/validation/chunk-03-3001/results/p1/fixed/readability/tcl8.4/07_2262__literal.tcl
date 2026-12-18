puts "FXMARK 07_2262__literal"
proc p {} { set n 1; foreach v {[incr n]} {}; puts $n }
p
