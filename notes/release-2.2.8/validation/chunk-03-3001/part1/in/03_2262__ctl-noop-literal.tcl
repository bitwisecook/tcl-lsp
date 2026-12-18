puts "FXMARK 03_2262__ctl-noop-literal"
proc p {} { set n 1; foreach v {a b} {}; puts $n }
p
