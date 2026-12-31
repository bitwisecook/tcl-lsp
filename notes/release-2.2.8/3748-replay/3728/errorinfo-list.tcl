set x {append ::log a; append ::log "b}
foreach s [list [list if 1 $x] [list foreach y 1 $x] [list eval $x]] {catch $s; puts "$errorInfo\n--"}
