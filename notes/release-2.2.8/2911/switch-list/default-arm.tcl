puts [switch -- a {b {set y 0} default {interp create child}}; interp eval child {set x 1}]
