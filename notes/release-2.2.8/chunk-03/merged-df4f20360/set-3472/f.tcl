proc p {} { set o 3; catch {try {throw {A B} msg} trap {A} {n o} - on error {n} {puts $n$o}} r; puts $r }
p
