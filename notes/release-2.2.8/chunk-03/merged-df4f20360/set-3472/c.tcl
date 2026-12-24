proc p {} { set n 41; set m 7; try {error a} on error {m o} - on ok {n} {puts $m}; puts $n; unset n }
p
