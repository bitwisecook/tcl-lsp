oo::class create C {initialise {variable count 0}; constructor {} {classvariable count; incr count}; method n {} {classvariable count; return $count}}
C new; puts [[C new] n]
