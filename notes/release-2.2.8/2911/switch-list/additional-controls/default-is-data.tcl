puts [switch -- a {default {interp create child} b {set x 1}}; interp eval child {set x 1}]
