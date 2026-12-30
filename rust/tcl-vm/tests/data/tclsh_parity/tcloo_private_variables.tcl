# Private variables (TIP 500).
if {[package vcompare [info tclversion] 9.0] < 0} {
    puts "no TIP 478"
    exit
}
proc t {script} {
    set map [list [info object namespace o] NS]
    foreach object {C D o} {
        lappend map [info object creationid $object] $object
    }
    set code [catch {uplevel #0 $script} result options]
    set errorcode [expr {$code == 1 ? [dict get $options -errorcode] : ""}]
    puts "[string trim $script]: $code|[string map $map $result]|$errorcode"
}
oo::class create C {export varname variable eval
 private variable x y
 variable pub
 constructor {} {set x 1; set pub 2}
 method a {} {my variable x; return [lsort [info vars]]}
 method b {} {my variable x; set x}
 method b2 {} {my variable x; incr x; list $x [my varname x]}
 method c {} {my varname x}
 method d o {$o varname x}
 method e {} {namespace upvar [self namespace] x q; info exists q}
 method f {} {my eval {my variable x; set x}}
 method g {} {my eval {my varname x}}
 method h {} {list [my varname x(a)] [my varname y(a)]}
 method i {} {info locals}
 method j {} {info exists x}
 method k {} {apply {{} {my varname x}  }}
 method l {} {list [namespace which -variable [my varname x]]}
 method m {} {my variable zz; set zz 9; list [my varname zz]}
}
oo::class create D {superclass C; variable x; private {variable y}
 method dd {} {set x 7; set y 8; list [my varname x] [my varname y] [my c]}
}
D create o
foreach m {a b b2 c {d ::o} {d ::C} e f g h i j k l m dd} {t "o $m"}
t {lsort [info object vars o]}
t {info object vars o x}
t {info object variables o}
t {info class variables C}
t {info class variables C -private}
t {info class variables C -foo}
t {info class variables C -private z}
oo::objdefine o {private variable x; method z {} {set x 11; list [my varname x] [my varname y]}}
t {o z}
t {lsort [info object vars o]}
t {info object variables o -private}
t {oo::define C {private variable a::b}}
t {oo::define C {private variable a(b)}}
t {oo::define C {private variable -clear}}
t {info class variables C -private}
t {oo::define C {private variable -set p q p; variable x}}
t {info class variables C -private}
t {info class variables C}
t {oo::define C {private variable -append p r; private variable -remove q}}
t {info class variables C -private}
t {oo::define C {private variable}}
t {o varname s; set [o varname s] 1; o varname s(b)}
t {o3 c}
t {oo::copy o o3; lsort [info object vars o3]}
