### n7
proc f {} {binary encode base64 abc; return ok}
puts [f]
### n7c
proc f {} {catch {binary encode base64 abc} m; return $m}
puts [f]
### dict
proc f {} {dict create a 1; return ok}
puts [f]
### lassign
proc f {} {string reverse abc; return ok}
puts [f]
### nested
proc f {} {return [string length [string reverse abc]]}
puts [f]
### lrep
proc f {} {lrepeat 2 a; return ok}
puts [f]
### dictmap
proc f {} {dict getwithdefault {a 1} b 2; return ok}
puts [f]
### strcat
proc f {} {string cat a b; return ok}
puts [f]
### lmapx
proc f {} {lmap x {1 2} {set x}; return ok}
puts [f]
### isx
proc f {} {string is dict {a b}; return ok}
puts [f]
### infoargs
proc f {} {lsort -stride 2 {a b}; return ok}
puts [f]
### trunc
proc f {} {expr {isqrt(4)}; return ok}
puts [f]
### top
puts [catch {string cat a b} m]
### deadset
proc f {} {set x [string cat a b]; return ok}
puts [catch f]
### deadcond
proc f {} {if {[string cat a b] eq "ab"} {return y}; return ok}
puts [catch f]
