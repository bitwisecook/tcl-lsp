set prefix ""; catch {puts $prefix[unset prefix]$prefix[interp create child]}; puts [interp eval child {set x 1}]
