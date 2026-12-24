# The frames a compiled catch, time and a caught script leave in errorInfo.
proc e {} { error "boom " }
proc a {} { set f e; catch $f; error $::errorInfo }
catch a; puts $errorInfo
proc a {} { set f e; catch {$f}; error $::errorInfo }
catch a; puts $errorInfo
proc a {} { set f e; catch {eval $f}; error $::errorInfo }
catch a; puts $errorInfo
proc a {} { set f {e; set x}; catch $f; puts $::errorInfo }
a
proc a {} { set f {set q 1; e}; catch $f; puts $::errorInfo }
a
set f e; catch $f; puts $::errorInfo
proc e {} { error "boom " }
proc a {} { set f e; catch $f; puts $::errorInfo }
puts A;a
set f e; catch $f; puts $::errorInfo
puts B;catch {e}; puts $::errorInfo
puts C;eval {catch {e}}; puts $::errorInfo
puts D;eval {catch $f}; puts $::errorInfo
puts F;rename catch kk; kk {e};puts $::errorInfo; rename kk catch
puts G;[format catch] {e};puts $::errorInfo
proc g {} { [format catch] {e}}; puts H; g;puts $::errorInfo
proc g {} { catch {e} m n}; puts I; catch g;puts $::errorInfo
proc g {} { catch $::f m}; puts J; catch g;puts $::errorInfo
proc g {} { catch {nosuch}}; puts K; catch g;puts $::errorInfo
set b "puts \"a"; set c {error x}; set d "set q 1; puts \"a"
proc p {} {global b; time $b}
foreach s {{time $b} {time $c} {time {error x}} {time $d} p {time {error x} 2}} { set errorInfo -; catch $s m; puts "$s => $errorInfo"}
