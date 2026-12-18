proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
proc p {} {
    set x CLEANCMD
    set z CLEANCMD
    if {$::env(BR0)} {upvar 0 x y0} else {upvar 0 z y0}
    set y0 CLEANCMD
    if {$::env(BR1)} {upvar 0 x y1} else {upvar 0 z y1}
    set y1 CLEANCMD
    if {$::env(BR2)} {upvar 0 x y2} else {upvar 0 z y2}
    set y2 CLEANCMD
    if {$::env(BR0)} {upvar 0 x y3} else {upvar 0 z y3}
    set y3 CLEANCMD
    if {$::env(BR1)} {upvar 0 x y4} else {upvar 0 z y4}
    set y4 CLEANCMD
    if {$::env(BR2)} {upvar 0 x y5} else {upvar 0 z y5}
    set y5 CLEANCMD
    set y0 [gets stdin]
    eval $x
}
p
