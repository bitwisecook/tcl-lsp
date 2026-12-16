proc mk {} { set a [list [interp create kid]] }
puts [interp eval kid {set x 1}]
