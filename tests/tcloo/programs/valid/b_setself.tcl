oo::class create C {method a {} {set self [self]; return [$self b]}; method b {} {return b}}
puts [[C new] a]
