catch {if 1 {append ::log a; append ::log "b}}
puts $errorInfo\n--
proc p {} {if 1 {append ::log a; append ::log "b}}
catch p; puts $errorInfo\n--
catch {while 1 {append ::log a; append ::log "b}}; puts $errorInfo\n--
catch {switch a a {append ::log a; append ::log "b}}; puts $errorInfo\n--
catch {catch {if 1 {append ::log "b}} m; error $m}; puts $errorInfo
