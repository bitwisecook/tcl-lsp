puts [switch -regexp -- abc {{^a} {interp create child}}; interp eval child {set x 1}]
