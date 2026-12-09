set xs {1}
array set cache {length L}
proc p {} { set c [string le abc] }
puts [p]
catch { foreach x $xs { set t [clock s] } } err; puts $err
set v $cache([string le length]); puts $v
set s {set c [string le]}; puts $s
