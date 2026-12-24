proc p {} { array set a {x 1}; array for {k q} {a} {puts $k$q} }
p
