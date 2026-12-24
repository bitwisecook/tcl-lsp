proc t args {
  set ::errorCode {}
  set c [catch {uplevel #0 $args} m]
  puts [list $args $c $m [expr {$c ? $::errorCode : {}}]]
}
t coroutine ::no::co eval {puts body; yield 1}
t namespace exists ::no
t coroutine no::co eval {puts body}
t namespace exists ::no
t coroutine :: eval {puts body}
t coroutine {} eval {puts body}
t coroutine a:: eval {puts body}
namespace eval here {}
t coroutine here::co eval {yield 5}
t here::co
t info commands here::*
t coroutine co nosuchcmd a
t info commands co
t interp alias {} ::al::x {} set
t namespace exists ::al
t interp alias {} al2::y::z {} set
t namespace exists ::al2::y
t rename nosuch ::rn::x
t namespace exists ::rn
t rename puts2 {}
proc src {} {return src}
t rename src ::rn2::dst
t namespace exists ::rn2
t ::rn2::dst
t rename ::rn2::dst ::rn3::
t namespace exists ::rn3
t rename ::rn2::dst rn4::
t rename ::rn2::dst {}
t namespace exists ::rn2
proc a {} {}; proc b {} {}
t rename a b
t rename a ::rn5::b
t rename b ::rn5::b
interp create k
t interp alias k ::ka::x {} set
t k eval {namespace exists ::ka}
t interp alias {} ::al::x {}
t namespace exists ::al
t proc ::pp::x {} {}
t namespace exists ::pp
# An ensemble's map names commands of the global namespace.
namespace eval mapped {proc a {} {return global}}
namespace eval holder {namespace eval mapped {proc a {} {return nested}}}
if {![catch {namespace ensemble create -command mapping -map {rooted ::mapped::a bare mapped::a}}]} {
    namespace eval holder {puts [list [mapping rooted] [mapping bare]]}
}
