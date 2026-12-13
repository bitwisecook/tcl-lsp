puts [switch -- a {{interp create child} {set y 0} default {set y 1}}; interp eval child {set x 1}]
