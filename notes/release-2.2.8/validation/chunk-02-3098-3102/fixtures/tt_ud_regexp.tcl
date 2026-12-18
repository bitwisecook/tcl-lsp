proc test {n d args} {uplevel 1 [dict get $args -body]}
test t1 d -body {regexp a a m; puts $m}
