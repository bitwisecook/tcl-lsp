proc pr {a b} {}; interp alias {} av {} pr 1; puts [catch {av} m]:$m
proc tr args {puts "T [lindex $args 0]"}; trace add execution pr enter tr; av 2
proc t2 args {puts [lrange $args 0 1]}
proc go s {set k K; catch {unset ::a}; array set ::a {K 1 (K) 2}; set ::a(K) 1; set ::a((K)) 1; trace add variable ::a unset t2; eval $s}
go {unset ::a($k)}; go {unset ::a(\x4b)}; go {unset ::a((K))}
