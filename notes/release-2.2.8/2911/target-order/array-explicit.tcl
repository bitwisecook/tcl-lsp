set arr(child) ok; set index [interp create child]; puts [list $arr($index)]; puts [interp eval child {set x 1}]
