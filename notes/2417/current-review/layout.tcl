proc top {} {catch {set x A} result; return $result}
proc control {} {catch {set x A} result; return $result}
puts [list [top] [control]]
