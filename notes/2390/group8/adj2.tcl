proc p {a} {lindex $a 0; return foo}
puts [p "\{"]
