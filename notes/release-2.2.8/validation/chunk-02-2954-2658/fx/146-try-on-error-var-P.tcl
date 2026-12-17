proc p {} {
try {error e} on error {m} {puts $m}
puts $m
}
p
