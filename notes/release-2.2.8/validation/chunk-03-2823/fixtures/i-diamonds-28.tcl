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
    if {$::env(BR0)} {upvar 0 x y6} else {upvar 0 z y6}
    set y6 CLEANCMD
    if {$::env(BR1)} {upvar 0 x y7} else {upvar 0 z y7}
    set y7 CLEANCMD
    if {$::env(BR2)} {upvar 0 x y8} else {upvar 0 z y8}
    set y8 CLEANCMD
    if {$::env(BR0)} {upvar 0 x y9} else {upvar 0 z y9}
    set y9 CLEANCMD
    if {$::env(BR1)} {upvar 0 x y10} else {upvar 0 z y10}
    set y10 CLEANCMD
    if {$::env(BR2)} {upvar 0 x y11} else {upvar 0 z y11}
    set y11 CLEANCMD
    if {$::env(BR0)} {upvar 0 x y12} else {upvar 0 z y12}
    set y12 CLEANCMD
    if {$::env(BR1)} {upvar 0 x y13} else {upvar 0 z y13}
    set y13 CLEANCMD
    if {$::env(BR2)} {upvar 0 x y14} else {upvar 0 z y14}
    set y14 CLEANCMD
    if {$::env(BR0)} {upvar 0 x y15} else {upvar 0 z y15}
    set y15 CLEANCMD
    if {$::env(BR1)} {upvar 0 x y16} else {upvar 0 z y16}
    set y16 CLEANCMD
    if {$::env(BR2)} {upvar 0 x y17} else {upvar 0 z y17}
    set y17 CLEANCMD
    if {$::env(BR0)} {upvar 0 x y18} else {upvar 0 z y18}
    set y18 CLEANCMD
    if {$::env(BR1)} {upvar 0 x y19} else {upvar 0 z y19}
    set y19 CLEANCMD
    if {$::env(BR2)} {upvar 0 x y20} else {upvar 0 z y20}
    set y20 CLEANCMD
    if {$::env(BR0)} {upvar 0 x y21} else {upvar 0 z y21}
    set y21 CLEANCMD
    if {$::env(BR1)} {upvar 0 x y22} else {upvar 0 z y22}
    set y22 CLEANCMD
    if {$::env(BR2)} {upvar 0 x y23} else {upvar 0 z y23}
    set y23 CLEANCMD
    if {$::env(BR0)} {upvar 0 x y24} else {upvar 0 z y24}
    set y24 CLEANCMD
    if {$::env(BR1)} {upvar 0 x y25} else {upvar 0 z y25}
    set y25 CLEANCMD
    if {$::env(BR2)} {upvar 0 x y26} else {upvar 0 z y26}
    set y26 CLEANCMD
    if {$::env(BR0)} {upvar 0 x y27} else {upvar 0 z y27}
    set y27 CLEANCMD
    set y0 [gets stdin]
    eval $x
}
p
