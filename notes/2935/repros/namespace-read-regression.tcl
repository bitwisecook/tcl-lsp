namespace eval ::x {}
puts I:[catch {namespace eval ::x {incr rel::cnt}} m]:$m:$::errorCode
puts J:[catch {incr nosuchns::cnt} m]:$m:$::errorCode
puts L:[catch {set nosuchns::cnt 1} m]:$m:$::errorCode
namespace eval ::present {}
puts K:[catch {incr ::present::cnt} m]:$m
