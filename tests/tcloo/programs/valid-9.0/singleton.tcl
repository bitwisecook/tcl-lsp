oo::singleton create S {variable n; constructor {} {set n 0}; method i {} {incr n}}
[S new] i; puts [[S new] i]
