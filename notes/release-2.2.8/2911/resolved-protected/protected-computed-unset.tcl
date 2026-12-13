set prefix ""; set key prefix; unset $key; catch {puts $prefix[interp create child]}; puts [interp eval child {set x 1}]
