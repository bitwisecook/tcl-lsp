namespace eval a {oo::class create Base {method m {} {return ab}}; namespace eval b {oo::class create Kid {superclass ::a::Base; method k {} {my m}}}}
puts [[a::b::Kid new] k]
