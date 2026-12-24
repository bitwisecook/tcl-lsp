### x1
proc f {n o} {if {$n == 0} {return {*}$o}; return [f [expr {$n-1}] $o]}
puts [catch {f 2 {-code break x}} m]$m
### x2
proc f {n o} {if {$n == 0} {return -code $o x}; return [f [expr {$n-1}] $o]}
puts [catch {f 2 break} m]$m
### x3
proc f {n o} {if {$n == 0} {return -level 2 $o}; return [f [expr {$n-1}] $o]}
puts [catch {f 2 y} m]$m
### x4
proc f {n o} {if {$n == 0} {return -code 03 $o}; return [f [expr {$n-1}] $o]}
puts [catch {f 2 y} m]$m
### x5
proc f {n o} {if {$n == 0} {return -code error -errorcode {A B} $o}; return [f [expr {$n-1}] $o]}
puts [catch {f 2 y} m]$m$errorCode
### x6
proc f {n o} {if {$n == 0} {return -options $o v}; return [f [expr {$n-1}] $o]}
puts [catch {f 2 {-code 4}} m]$m
### x7
proc f {n o} {if {$n == 0} {return -code return $o}; return [f [expr {$n-1}] $o]}
puts [catch {f 2 y} m]$m
### x8
proc f {n o} {if {$n == 0} {return -code error -errorcode [list A $o] $o}; return [f [expr {$n-1}] $o]}
puts [catch {f 2 y} m]$m$errorCode
