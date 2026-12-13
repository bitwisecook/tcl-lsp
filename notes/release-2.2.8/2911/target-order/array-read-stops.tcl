set arr(other) ok; catch {puts [list $arr([interp create child])]}; puts [interp eval child {set x 1}]
