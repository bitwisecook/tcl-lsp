namespace eval sup {proc log {l m} {return $l$m}; namespace export log}
oo::class create C {constructor {} {namespace path [concat [namespace path] ::sup]}; method m {} {log a b}}
puts [[C new] m]
