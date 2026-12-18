proc test {n d args} {uplevel 1 [dict get $args -body]}
test t2 d -body {puts $x}
