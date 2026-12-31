set log {}; set x {append ::log a; append ::log "b}
puts [catch {subst "\[$x\]"} m]:$m:$log
