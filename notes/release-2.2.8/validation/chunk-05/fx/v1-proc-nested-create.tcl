proc mk {} { return [string length [list [interp create kid]]] }
mk
puts [interp eval kid {set x 1}]
