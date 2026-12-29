# `if`, `while`, `for` and `switch` run through a computed name (#3512, #3530).
proc say {name script} {set c [catch {uplevel #0 $script} m]; puts "$name: $c [string range $m 0 200]"; if {$c == 1} {puts "  [string range [string map [list \n |] $::errorInfo] 0 600] $::errorCode"}}
set W while; set F for; set I if; set S switch; set E expr
say w1 {set i 0; $W {$i < 3} {incr i}; set i}
say w2 {$W {[error cond]} {}}
say w3 {$W {1} {
  error body}}
say w4 {$W {1} {break}}
say w5 {$W {"a"} {break}}
say w6 {$W 1}
say f1 {$F {error init} 1 {} {}}
say f2 {set l {}; $F {set i 0} {$i<4} {incr i} {if {$i==1} continue; lappend l $i}; set l}
say f3 {$F {} 1 {error nxt} {}}
say f4 {$F {} 1 {break} {}}
say f5 {$F {} 1 {} {error bd}}
say f6 {$F {} {1+} {} {}}
say i1 {$I 0 a elseif 1 {set x elif} else b}
say i2 {$I 1 {set x 1} else}
say i3 {$I 1}
say i4 {$I 1 then}
say i5 {$I}
say i6 {$I 0 then {} elseif}
say i7 {$I 1 {set x 1} a b c}
say i8 {$I {[error cnd]} {}}
say i9 {$I 1 {error b}}
say i10 {$I 0 {}}
say i11 {$I 1 {set x "}}
say s1 {$S -glob abc {a* {error sw} default {}}}
say s2 {switch -regexp abc {a.* {error sw} default {}}}
say s3 {foreach x {1 2 3} {switch -glob $x {2 break default continue}}; set x}
say s4 {switch -glob a {a {set x "}}}
if {[info commands coroutine] eq ""} {
    puts "no coroutines"
    exit
}
say ci {proc cf {} {coroutine cc apply {{} {set e {[error in] + 1}; expr $e}}}; cf}
say cj {coroutine cc apply {{} {set e {[set zz 1] + "a"}; expr $e}}}
say ck {coroutine cc apply {{} {set e {[set zz 1] + }; expr $e}}}
say cm {coroutine cc apply {{} {set e {[set zz 0x10]}; expr $e}}}
say cn {coroutine cc apply {{} {while {[error wh]} {}}}}
say co {proc wr {} {set W while; $W 1 {return -code error early}}; wr}
say cp {proc wr {} {set W while; $W 1 {return r}; return x}; wr}
say cq {coroutine cc apply {{} {set e {[set zz a]}; if $e {}}}}
