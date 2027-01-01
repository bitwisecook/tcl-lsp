# A name that is a variable, or that has traces, does not become a link.
proc try1 {c} {set code [catch {uplevel 1 $c} r]; if {$code} {append r " / $::errorCode"}; return "$code $r"}
proc tr args {puts "T $args"}
set v 1; array set R {a 1}; set S 5
proc f {} {
  set a 1; array set b {x 1}
  foreach c {{global a} {variable a} {upvar #0 v a} {upvar 0 b(x) a} {global b} {variable b 3} {upvar #0 v b} {upvar 0 a a} {upvar 0 a b} {namespace upvar :: v a} {upvar #0 v new} {upvar #0 S new} {global S} {upvar #0 v S} {set S} {global v} {upvar 0 a v} {set v}} {puts "$c: [try1 $c]"}
  puts "$a [array get b] [set new]"
  trace add variable u write tr
  foreach c {{upvar #0 v u} {global u} {variable u}} {puts "$c: [try1 $c]"}
  trace add variable a write tr; trace add variable b(x) read tr; trace add variable w(q) read tr; trace add variable b array tr
  foreach c {{upvar #0 v a} {upvar #0 v b} {upvar #0 v w}} {puts "$c: [try1 $c]"}
  unset a; puts [try1 {upvar #0 v a}]
  upvar #0 undefd z; puts [try1 {upvar #0 v z; set z}]
  trace add variable z write tr; puts [try1 {upvar #0 S z; set z}]; set z 7; puts $::v
}
f; puts [array get R]$v$S
proc g {S} {global S; set S 9}; puts [try1 {g 1}]
proc h {} {foreach S {1 2} {}; global S}; puts [try1 h]
proc k {} {global S; global S; variable S; upvar #0 S S; set S}; puts [try1 k]
proc l {} {upvar 1 nosuch x; upvar 1 S x; set x}; puts [try1 l]
proc m {args} {upvar 1 [lindex $args 0] args; set args}; puts [try1 {m S}]
namespace eval ns {variable q 1; proc p {} {set q 3; variable q; set q}; proc r {} {variable q; variable q 5; set q}; upvar #0 S n1; proc t {} {variable n1; set n1}}
puts [try1 ns::p]; puts [try1 ns::r]; puts [try1 ns::t]
namespace eval ns {puts [catch {upvar #0 S q} r]$r; puts [catch {global S; info exists S} r]$r}
puts [try1 {upvar 0 v S}]; puts [try1 {upvar 0 v fresh; set fresh}]; puts [try1 {upvar 0 S fresh; set fresh}]
unset S; puts [try1 {upvar 0 v S; set S}]
unset -nocomplain S z a b q e x; set S 5; namespace eval other {variable x 3}
proc h1 {} {set z 1; variable z 7}; catch h1 r; puts $r,$errorCode
catch {unset z}
proc h2 {} {set S 1; global S}; catch h2 r; puts $r,$errorInfo
proc h3 {} {global S; global S; variable S; upvar #0 S S; set S}; puts [catch h3 r]$r
proc h4 {} {global S; upvar #0 e S; set S 3; return $::e}; puts [h4],$S
proc h5 {} {trace add variable q write t; global q}; puts [catch h5 r]$r
proc h6 {} {trace add variable q write t; upvar #0 S q}; puts [catch h6 r]$r
proc h7 a {global a}; puts [catch {h7 1} r]$r
proc h8 {} {set a(1) 2; unset a; global a; info exists a}; puts [catch h8 r]$r
proc h9 {} {upvar 0 a b; upvar 0 b a}; puts [catch h9 r]$r
proc h10 {} {upvar 0 a b; set a 1; upvar 0 S b; list [info exists a] [info exists b]}; puts [catch h10 r]$r
puts [catch {namespace eval n5 {variable v 1; upvar #0 S v}} r]$r
puts [catch {namespace eval n5 {namespace upvar :: S v}} r]$r
puts [catch {upvar #0 S n5::v} r]$r
puts [catch {upvar #0 S S} r]$r
puts [catch {variable n5::v 9 ::n5::w 8} r]$r,$n5::v,$S
namespace eval ns2 {global S; puts [info vars ::ns2::*]}
global S nosuch; puts [info vars nosuch]
namespace eval n6 {variable w; upvar #0 S w; puts [catch {set w} r]$r}
namespace eval n8 {variable ::other::x; puts [info exists x],[info vars ::n8::*]}
