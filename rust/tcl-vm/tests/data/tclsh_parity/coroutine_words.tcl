# A coroutine suspends in any word, expression, loop or body of a command (#3512, #3530).
if {[info commands coroutine] eq ""} {
    puts "no coroutines"
    exit
}
proc run {name body {more {x x x x x}}} {
    set out {}
    if {[catch {coroutine c apply [list {} $body]} r]} {
        puts "$name: error $r [string map [list \n |] $::errorInfo]"
        return
    }
    lappend out $r
    foreach m $more {
        if {[info commands c] eq ""} break
        if {[catch {c $m} r]} {
            puts "$name: $out error $r [string map [list \n |] $::errorInfo]"
            return
        }
        lappend out $r
    }
    if {[info commands c] ne ""} {rename c {}}
    puts "$name: $out"
}
run while1 {while {[yield 15] ne "x"} {}; return w}
run while2 {set n 0; while {[yield $n] eq "x" && $n < 3} {incr n}; return w$n}
run while3 {set n 0; while {[set v [yield $n]] ne ""} {incr n; if {$n > 2} break}; return w$n}
run for1 {for {set i [yield a]} {[yield b] eq "x" && [incr z] < 3} {yield c} {}; return f$i}
run if1 {if {[yield 1] eq "x"} {return y} else {return n}}
run expr1 {expr "\[yield 8] eq {x}"}
run expr2 {set e {[yield 8] eq "x"}; expr $e}
run expr3 {set e {[yield 8] eq "x"}; if $e {return y}}
run expr4 {set e {[yield 8] ne "x"}; while $e {}; return done}
run expr5 {expr {[yield 1] eq [yield 2]}}
run expr6 {expr 1 + \[string length \[yield 3]]}
run switch {switch [yield 1] x {yield 2; return sw}}
run sw2 {switch -regexp [yield 1] {x {return [yield k]}}}
run try {try {yield 1} on ok r {yield h$r} finally {yield f}}
run dictfor {dict for {k v} {a 1 b 2} {yield $k}; return d}
run lmap {lmap a {1 2} {yield $a}}
proc y {} {yield 1; return got1}
namespace ensemble create -command e -map {y y}
run ens {e y}
run subst {subst {a[yield 1]b[yield 2]}}
run apply {apply {{} {yield 1; return ap}}}
run uplevel {uplevel 0 {yield 1}}
run time {time {yield}}
run interp {interp eval {} {yield}}
run lsort {lsort -command {apply {{a b} {yield; string compare $a $b}}} {b a}}
run regsub {regsub -all a aa [yield q]}
run trace {set t 1; trace add variable t write {apply {args {yield t}}}; set t 2}
proc unk args {yield u; return unk$args}
run unknown {namespace eval ::u {namespace unknown ::unk; nosuch 1}}
proc run {name body {more {1 1 1 0 0 0}}} {
    set out {}
    if {[catch {coroutine c apply [list {} $body]} r]} {
        puts "$name: error $r [string map [list \n |] $::errorInfo]"
        return
    }
    lappend out $r
    foreach m $more {
        if {[info commands c] eq ""} break
        if {[catch {c $m} r]} {
            puts "$name: $out error $r [string map [list \n |] $::errorInfo]"
            return
        }
        lappend out $r
    }
    if {[info commands c] ne ""} {rename c {}}
    puts "$name: $out"
}
run w1 {while {[yield a]} {yield b}; return w}
run w2 {while {[yield a]} {}; return w}
run w3 {for {} {[yield a]} {yield c} {yield b}; return w}
run w4 {while 1 {if {![yield a]} break}; return w}
run w6 {set w while; $w {[yield a]} {yield b}; return w}
run i1 {set i if; $i {[yield a]} {yield b}; return w}
run i2 {if [yield a] {yield b}; return w}
run i3 {if "\[yield a]" {yield b}; return w}
run f6 {set w for; $w {yield i} {[yield a]} {yield n} {yield b}; return w}
run s1 {switch -glob [yield a] {1* {yield b; return s} default {return d}}}
run s2 {set s switch; $s [yield a] {1 {yield b; return s} default {return d}}}
run s3 {switch [yield a] {1 {yield b; return s} default {return d}}}
run d1 {dict with d {yield a}}
run n1 {set x "q[yield a]r[yield b]"; return $x}
run n2 {if {"q[yield a]r" eq "q1r"} {return y}}
run n3 {set a([yield a]) 1; array names a}
run n4 {string length [string cat [yield a] x]}
run n5 {return $a([yield a])}
run n6 {expr {pow([yield a],[yield b]) + 1}}
run n7 {expr {[yield a] ? [yield b] : [yield c]}}
run n8 {lindex [list 1 2 3] [yield a]}
run n9 {foreach x [yield a] {yield $x}; list a[yield z]b}
run ev {eval "yield a; yield b"}
run na {namespace eval ::q [list yield a]}
run cat {catch {yield a; error [yield b]} m; return $m}
run brk {while 1 {set v [yield a]; if {$v} continue; break}; return z}
run oc {oo::class create ::K {constructor {} {yield a}}; ::K destroy; return k}
run def {oo::define oo::object {}; oo::class create ::K2 [list method m {} [list yield [yield a]]]; [::K2 new] m}
proc run {name body {more {1 2 3 4 5 6}}} {
    set out {}
    if {[catch {coroutine c apply [list {} $body]} r]} {
        puts "$name: error $r [string map [list \n |] $::errorInfo]"
        return
    }
    lappend out $r
    foreach m $more {
        if {[info commands c] eq ""} break
        if {[catch {c $m} r]} {
            puts "$name: $out error $r [string map [list \n |] $::errorInfo]"
            return
        }
        lappend out $r
    }
    if {[info commands c] ne ""} {rename c {}}
    puts "$name: $out"
}
proc id {args} {return $args}
run m1 {set x "q[yield a]r[yield b]"}
run m2 {id "q[yield a]r[yield b]" z}
run m3 {set y 9; id "$y[yield a]$y" [yield b]}
run m4 {set a(1) one; set k 1; return "$a([yield k])x"}
run m5 {set a(1) one; id $a([yield k])}
run m6 {id a[yield b]}
run m7 {id {*}[yield l] end}
run m8 {string length "ab[yield b]"}
run m9 {set n "v[yield b]"; set $n}
run m10 {set v(x[yield b]) 2; array get v}
run m11 {return "a[yield b]\n[yield c]"}
run m12 {set x "a[yield b][error boom]"}
run m13 {set c set; $c x "a[yield b]c[yield d]"}
run m14 {if {"a[yield b]" eq "a1"} {return yes} else {return no}}
run m15 {set l [list "a[yield b]" "c[yield d]"]; set l}
run m16 {foreach i "1 [yield b] 3" {lappend r $i}; set r}
run m17 {switch "a[yield b]" a1 {return one} default {return "d[yield e]"}}
run m18 {catch {error "a[yield b]"} m; set m}
run m19 {set x [string cat "a[yield b]" [yield c]]}
run m20 {eval "set x [yield b]"}
run m21 {set x "a[break]b"}
run m22 {append x "a[yield b]" "c[yield d]"; lappend x "a[yield b]"; set x}
run m24 {set x "a[id "b[yield c]"]d"}
run m25 {incr x "1[yield b]"}
run m26 {set d [dict create "a[yield b]" "c[yield d]"]; dict set d "x[yield]" "y[yield]"; set d}
run m27 {puts "got [yield] and [yield]"}
run m28 {set x "[yield a][yield b]"}
run m29 {set x a[yield b]\t[yield c]\u0041}
puts "q[id a]b[id "x [id y]"]"
