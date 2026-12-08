# relative qualified global fallback (8.x alt search)
namespace eval ::rel {variable q rootrel}
namespace eval ::x {}
proc link {} {upvar 1 rel::q alias; return $alias}
puts A:[catch {namespace eval ::x {::link}} m]:$m
puts B:[catch {namespace eval ::x {set rel::q}} m]:$m
# upvar 0 at namespace eval :: nested in proc
proc p0 {} {namespace eval :: {upvar 0 gx gy}; return [list [info exists ::gy] [catch {set ::gy} m] $m]}
set gx G
puts C:[p0]
# info level in namespace eval
puts D:[namespace eval ::x {info level}]
# upvar #N == current level in namespace eval
namespace eval ::ns {set z nsz}
set z rootz
puts E:[namespace eval ::ns {upvar #1 z zz; set zz}]
# self upvar
puts F:[catch {upvar 0 gx gx} m]:$m
puts G:[catch {namespace eval ::ns {upvar 0 z z}} m]:$m
proc ps {} {set a 1; upvar 0 a a}
puts H:[catch ps m]:$m
