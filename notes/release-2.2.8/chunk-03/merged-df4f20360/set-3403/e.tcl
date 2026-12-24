proc p {} { array set k {a 1}; array set k {a 2}; puts $k(a) }
p
