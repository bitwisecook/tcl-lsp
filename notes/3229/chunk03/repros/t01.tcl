set n 9223372036854775807
set d 1
catch {incr n $d} r
puts $r
set c incr
set m 9223372036854775807
catch {$c m 1} r
puts $r
