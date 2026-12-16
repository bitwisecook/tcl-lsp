proc p {} {set x 1; switch -- [incr x] {2 {return "two $x"} default {return other}}}
puts [p]
