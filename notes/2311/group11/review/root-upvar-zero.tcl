set gx G
namespace eval :: {upvar 0 gx gy}
proc later {} {set gx LOCAL; return $::gy}
puts A:[catch {set gy} m]:$m:[later]
namespace inscope :: {upvar 0 gx gz}
puts B:[catch {set gz} m]:$m
