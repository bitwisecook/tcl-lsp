interp create child; set arr() ok; catch {puts [list $arr([interp delete child])]}; puts [interp eval child {set x 1}]
