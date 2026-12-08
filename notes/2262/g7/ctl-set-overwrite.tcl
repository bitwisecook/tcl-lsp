proc p {} { set n 1; foreach v [set n 5] {}; puts $n }
p
