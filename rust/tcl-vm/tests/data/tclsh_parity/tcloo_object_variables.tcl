# The variables an object's methods `variable` and `varname` reach.
if {[package vcompare [info tclversion] 8.6] < 0} {
    puts "no TclOO"
    exit
}
proc t {script} {
    set ns [info object namespace o]
    set code [catch {uplevel #0 $script} result options]
    set errorcode [expr {$code == 1 ? [dict get $options -errorcode] : ""}]
    puts "[string trim $script]: $code|[string map [list $ns NS] $result]|$errorcode"
}
namespace eval N {variable t 5; variable arr; array set arr {e 1}}
oo::class create C {export varname eval variable
 method v args {my variable {*}$args; info locals}
}
C create o
rename o ::o2; rename o2 o
t {o varname}
t {o varname a b}
t {o varname a}
t {info exists [o varname a]}
t {namespace which -variable [o varname a]}
t {o v a}
t {o v a(b)}
t {o v a::b}
t {o v ::a}
t {o v {a b}}
t {o v a(}
t {o varname a(b)}
t {o varname arr(b)}
t {array exists [info object namespace o]::arr}
t {info exists [info object namespace o]::arr(b)}
t {array names [info object namespace o]::arr}
t {o varname ::N::t}
t {o varname ::N::arr(e)}
t {o varname N::arr(e)}
t {o varname ::nope::x}
t {o eval {namespace upvar ::N t lt arr(e) le arr la}}
t {o varname lt}
t {o varname le}
t {o varname la}
t {o varname la(q)}
t {o varname la(e)}
t {lsort [info object vars o]}
t {set [o varname a] 1}
t {o varname a(b)}
t {set [o varname nn(b)] 1}
t {lsort [info object vars o]}
t {o v nn}
t {o v nn(b)}
t {o v}
t {o variable a b}
t {o variable a::c}
t {o variable a(c)}
t {o eval {my variable a}}
t {set a}
proc p {} {o variable a; set a}
t p
proc p2 {} {set a 5; o variable a; set a}
t p2
proc p3 {} {upvar #0 zz a; o variable a; set a}
t p3
t {o varname ""}
t {o v ""}
t {o v a:b :a a:}

# A copy
o destroy
oo::object create o
set n [info object namespace o]
proc p {} {global n; namespace upvar $n z l; set l 1}
p
puts 1[info object vars o]
proc p {} {global n; upvar #0 ${n}::z2 l; set l 1}
p
puts 2[info object vars o]
proc p {} {global n; upvar 0 ${n}::z3 l; set l 1}
p
puts 3[info object vars o]
oo::objdefine o export eval
o eval {set z4 1}
puts 4[lsort [info object vars o]]
set ${n}::z5 1
puts 5[lsort [info object vars o]]
o eval {variable z6 1}
puts 6[lsort [info object vars o]]
oo::copy o o2
puts 7[lsort [info object vars o2]]
o eval {array set z7 {a 1}; variable z8}
oo::copy o o3
puts 8[lsort [info object vars o3]]
