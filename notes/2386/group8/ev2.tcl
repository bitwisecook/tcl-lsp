proc p {l} {catch {eval {set l 2}}; return $l}
puts [p 1]
