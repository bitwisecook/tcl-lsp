### ret-lit/set
proc h {} {return [uplevel 1 {set k}]}
proc g {} {set k 7; set r [h]; return $r}
puts [catch {g} m]:$m
### ret-lit/ret
proc h {} {return [uplevel 1 {set k}]}
proc g {} {set k 7; return [h]}
puts [catch {g} m]:$m
### ret-lit/stmt
proc h {} {return [uplevel 1 {set k}]}
proc g {} {set k 7; h; return x}
puts [catch {g} m]:$m
### ret-lit/puts
proc h {} {return [uplevel 1 {set k}]}
proc g {} {set k 7; puts [h]; return x}
puts [catch {g} m]:$m
### ret-word/set
proc h {} {return [uplevel 1 set k]}
proc g {} {set k 7; set r [h]; return $r}
puts [catch {g} m]:$m
### ret-list/set
proc h {} {return [uplevel 1 [list set k]]}
proc g {} {set k 7; set r [h]; return $r}
puts [catch {g} m]:$m
### ret-list/ret
proc h {} {return [uplevel 1 [list set k]]}
proc g {} {set k 7; return [h]}
puts [catch {g} m]:$m
### ret-list/stmt
proc h {} {return [uplevel 1 [list set k]]}
proc g {} {set k 7; h; return x}
puts [catch {g} m]:$m
### ret-list/puts
proc h {} {return [uplevel 1 [list set k]]}
proc g {} {set k 7; puts [h]; return x}
puts [catch {g} m]:$m
### ret-dollar/set
proc h {} {return [uplevel 1 {expr {$k+1}}]}
proc g {} {set k 7; set r [h]; return $r}
puts [catch {g} m]:$m
### ret-dollar/ret
proc h {} {return [uplevel 1 {expr {$k+1}}]}
proc g {} {set k 7; return [h]}
puts [catch {g} m]:$m
### ret-dollar/stmt
proc h {} {return [uplevel 1 {expr {$k+1}}]}
proc g {} {set k 7; h; return x}
puts [catch {g} m]:$m
### ret-dollar/puts
proc h {} {return [uplevel 1 {expr {$k+1}}]}
proc g {} {set k 7; puts [h]; return x}
puts [catch {g} m]:$m
### set-sub/set
proc h {} {set v [uplevel 1 {set k}]; return $v}
proc g {} {set k 7; set r [h]; return $r}
puts [catch {g} m]:$m
### puts-sub/set
proc h {} {puts [uplevel 1 {set k}]}
proc g {} {set k 7; set r [h]; return $r}
puts [catch {g} m]:$m
### puts-sub/ret
proc h {} {puts [uplevel 1 {set k}]}
proc g {} {set k 7; return [h]}
puts [catch {g} m]:$m
### puts-sub/stmt
proc h {} {puts [uplevel 1 {set k}]}
proc g {} {set k 7; h; return x}
puts [catch {g} m]:$m
### puts-sub/puts
proc h {} {puts [uplevel 1 {set k}]}
proc g {} {set k 7; puts [h]; return x}
puts [catch {g} m]:$m
### stmt-last/set
proc h {} {uplevel 1 {set k}}
proc g {} {set k 7; set r [h]; return $r}
puts [catch {g} m]:$m
### stmt/set
proc h {} {uplevel 1 {puts $k}; return x}
proc g {} {set k 7; set r [h]; return $r}
puts [catch {g} m]:$m
### stmt/ret
proc h {} {uplevel 1 {puts $k}; return x}
proc g {} {set k 7; return [h]}
puts [catch {g} m]:$m
### stmt/stmt
proc h {} {uplevel 1 {puts $k}; return x}
proc g {} {set k 7; h; return x}
puts [catch {g} m]:$m
### stmt/puts
proc h {} {uplevel 1 {puts $k}; return x}
proc g {} {set k 7; puts [h]; return x}
puts [catch {g} m]:$m
### catch/set
proc h {} {catch {uplevel 1 {set k}} v; return $v}
proc g {} {set k 7; set r [h]; return $r}
puts [catch {g} m]:$m
### ifcond/set
proc h {} {if {[uplevel 1 {info exists k}]} {return y}; return n}
proc g {} {set k 7; set r [h]; return $r}
puts [catch {g} m]:$m
### hash/set
proc h {} {return [uplevel #1 {set k}]}
proc g {} {set k 7; set r [h]; return $r}
puts [catch {g} m]:$m
### nolevel/set
proc h {} {return [uplevel {set k}]}
proc g {} {set k 7; set r [h]; return $r}
puts [catch {g} m]:$m
### quoted/set
proc h {} {return "x[uplevel 1 {set k}]"}
proc g {} {set k 7; set r [h]; return $r}
puts [catch {g} m]:$m
### retexpr/set
proc h {} {return [expr {[uplevel 1 {set k}]+1}]}
proc g {} {set k 7; set r [h]; return $r}
puts [catch {g} m]:$m
### upvar-sub/set
proc h {} {return [upvar 1 k z][set z]}
proc g {} {set k 7; set r [h]; return $r}
puts [catch {g} m]:$m
### eval/set
proc h {} {return [eval {uplevel 1 {set k}}]}
proc g {} {set k 7; set r [h]; return $r}
puts [catch {g} m]:$m
### ret2/set
proc h {} {return [string trim [uplevel 1 {set k}]]}
proc g {} {set k 7; set r [h]; return $r}
puts [catch {g} m]:$m
