oo::class create C {variable n; method set1 {} {set n 1; set o [self]; $o show; set n 2; return}; method show {} {puts $n}}
[C new] set1
