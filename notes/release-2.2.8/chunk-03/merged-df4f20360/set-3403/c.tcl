proc p {} { set k(b) 1; array set k {a 1}; puts [lsort [array names k]] }
p
