from b import *
P=[]
C=['set $v 5','set $v','incr $v','unset -nocomplain $v','foreach $v {77} {}','append $v z','lassign {7} $v','upvar 0 $v m; incr m','catch {error E} $v','regexp b abc $v','try {error E} on error $v {}','try {error E} on error "$v zz" {}','lmap $v {77} {}','dict for "$v zz" {a b} {}','scan 9 %d $v','global $v','binary scan A a $v','gets $fd $v','dict set $v a 1','lset $v 0 7','info exists $v','array exists $v','array unset $v','eval {set $v 5}','vv $v','trace add variable $v read cb','namespace upvar ::ns x $v']
S=['switch x "[@]" {puts A} default {puts B}','switch -- a [list "[@]a" {puts A} default {puts B}]','switch [@] {5 {puts five} 41 {puts fo} default {puts df}}','switch -regexp -- "[@]" {^4 {puts fo} default {puts df}}','set z [list {*}[@]]; puts $z','puts "x[string length "[@]"]"','incr t [string length [@]]','incr t -[string length [@]]','for {set i [string length [@]]} {$i<1} {incr i} {}','for {set i 0} {$i<2} {incr i 1[@]1} {}; puts $i','while {[string length "[@]"]>50} {}','if {[string length "a[@]"] > 0} {puts y}','puts [expr {[string length "[@]"]+1}]','puts [expr {0 ? "[@]" : "no"}]','puts [expr {1 ? "[@]" : "no"}]','puts [expr {"[@]" in {5 41}}]','puts [expr {0 && "[@]" eq ""}]','set {q} "[@]"; puts $q','set arr([@]) 1; puts [array names arr]','append s [@] [@]; puts $s','return [@]','return -code ok "[@]"','error "e[@]"','foreach q "[@]" {puts q$q}','foreach q 1 r "[@]" {puts q$r}','try {error a b c} trap "[@]" {} {puts hit} on error {} {puts miss}','catch {error "[@]"} r; puts $r','puts [if {"[@]" eq "5"} {set q 1}]','incr t [expr {[string length "[@]"]}]','lappend s [@]; puts $s','puts [set q "[@]"]','puts [subst {[@]}]','set x$t [@]','namespace eval ::ns [list set k [@]]; puts $::ns::k','time {@} 1','if 1 "@"','proc zz {} [list return [@]]; puts [zz]','list a b [@]','expr {[string length "[@]"]}','{*}[list puts [@]]','puts stdout [@]','puts [catch {puts "[@]"} r]$r','uplevel 0 {puts "[@]"}','puts [apply {{} {return 1}}][@]','incr t [catch {@}]','switch [catch {@}] {0 {puts ok} 1 {puts bad}}','foreach [list q [string length [@]]] {1 2} {}','lmap q [list [@]] {set q}','dict for {a b} [list k [@]] {puts $a$b}','if {$t} {} elseif {"[@]" ne "zz"} {puts E}']
AF=['puts "$n $n"','puts [info exists n]; set n 8; puts $n','unset -nocomplain n; set n 2; puts $n','puts [info exists n]','set v 5; puts $v$t','']
import itertools
for c,s in itertools.product(C,S):
    if ';' in c and ('"' in s and 0): continue
    for a in random.sample(AF,2):
        b=s.replace('@',c)
        ini='set t 0\nset n 41'
        tr="proc vv {x} {upvar 1 $x y; append y Q; return 5}\nproc cb args {puts CB}\nnamespace eval ::ns {variable x 1}\n"
        if 'fd' in c: ini+='\nset fd [open /etc/hostname]'
        P.append((tr+(f'proc p {{v}} {{\n{ini}\n{b}\n{a}\n}}\nputs [catch {{p n}} r]$r\n' if random.random()<.6 else f'set v n\n{ini}\n{b}\n{a}\nputs $t\n'),'8.6'))
print(len(P)); random.shuffle(P)
r=campaign(P[:int(sys.argv[1])]); pickle.dump(r,open('w.pk','wb')); print(summary(r))
