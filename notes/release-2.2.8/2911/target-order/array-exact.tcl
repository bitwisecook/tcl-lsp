set arr(child) ok; puts [list $arr([interp create child])]; puts [interp eval child {set x 1}]
