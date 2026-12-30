proc w2 {} {set d {a 1}; dict with d {set d "a b c"; error z}}; puts [catch w2 m]:$m; puts $errorInfo
