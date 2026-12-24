proc p {} { set n 41; try {error a} on error {n o} - on return {n o} {puts $n}; puts $n }
p
