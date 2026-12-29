oo::class create C {variable n; method a {} {set n 1; my show; set n 2; my show}; method show {} {puts $n}}
[C new] a
