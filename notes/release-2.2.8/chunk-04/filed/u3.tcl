### write-ret
proc h {} {return [uplevel 1 {set k 9}]}
proc g {} {set k 7; set r [h]; return $k$r}
puts [g]
### write-incr
proc h {} {return [uplevel 1 {incr k}]}
proc g {} {set k 7; h; if {$k == 7} {return same}; return $k}
puts [g]
### write-puts
proc h {} {puts [uplevel 1 {incr k}]}
proc g {} {set k 7; h; return $k}
puts [g]
### top
proc h {} {return [uplevel 1 {set k}]}
set k 7; puts [h]
### glob
proc h {} {return [uplevel #0 {set k}]}
set k 7; puts [h]
### tworead
proc h {} {return [uplevel 1 {set k}]}
proc g {c} {set k 7; if {$c} {set k 8}; return [h]}
puts [catch {g 1} m]:$m
### overwrite
proc h {} {return [uplevel 1 {set k}]}
proc g {} {set k 7; puts [h]; set k 8; return $k}
puts [catch {g} m]:$m
### dyn-body
proc h {b} {return [uplevel 1 $b]}
proc g {} {set k 7; return [h {set k}]}
puts [catch {g} m]:$m
### method
oo::class create C {method h {} {return [uplevel 1 {set k}]}}
proc g {} {set k 7; return [[C new] h]}
puts [catch {g} m]:$m
