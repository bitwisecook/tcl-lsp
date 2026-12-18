puts "FXMARK 04_2262__ctl-set-overwrite"
proc p {} { set n 1; foreach v [set n 5] {}; puts $n }
p
