puts "FXMARK 02_2262__ctl-list-read"
proc p {} { set n 1; foreach v [list $n] { puts 1 }; set n 2; puts 2 }
p
