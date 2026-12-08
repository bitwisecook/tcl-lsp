proc p {} { set n 1; foreach v [list $n] { puts $v }; set n 2; puts $n }
p
