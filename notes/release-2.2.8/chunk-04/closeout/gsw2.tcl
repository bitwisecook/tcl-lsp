### list-esc
proc p {} {set long 1; switch a "a {puts \$long}"}
p
### list-esc2
proc p {} {set long 1; switch a "a {puts \$long; puts ok} b {puts x}"; return 1}
puts [p]
### elem
namespace eval ns {variable kind; array set kind {}}
proc ns::put {name v} {variable kind
switch -exact -- $kind($name) {0 {error bad} default {# c
}}
return ok}
set ns::kind(q) 0
puts [catch {ns::put q a} m]:$m
### elem2
proc p {name} {set kind(q) 0; switch -exact -- $kind($name) {0 {puts zero} default {puts d}}}
p q
### elem3
proc p {name} {upvar #0 kind kind; switch -glob -- $kind($name) {0 {puts zero} {*(*} {puts paren} default {puts d}}}
set kind(q) 0; p q
### word-esc
proc p {} {set long 1; switch a a "puts \$long"}
p
### subj
proc p {n} {switch -exact -- x$n {x0 {puts zero} default {puts d}}; switch -- [string trim $n] {0 {puts z} default {puts d}}; switch -- "$n" {0 {puts z} default {puts d}}; switch -- ${n} {0 {puts z} default {puts d}}}
p 0
### elem4
proc p {} {set k(a) 0; switch -- $k(a) {0 {puts z} default {puts d}}; set k(a) 1; switch -- $k(a) {0 {puts z} default {puts d}}}
p
### nested-if
proc p {} {if 1 "puts \$::tcl_platform(platform)"; while 1 "puts \"a\"; break"}
p
### w1
proc p {} {set v 1; switch a a "puts \$v; puts \[set v\]"; return x}
puts [p]
### w2
proc p {} {switch a a puts\ hi; return x}
puts [p]
### w3
proc p {} {switch a a "puts a\\\\tb" b {puts c}; return x}
puts [p]
### w4
proc p {} {switch a "a {puts a\\\\tb} b {puts c}"; return x}
puts [p]
### w5
proc p {} {switch z "a {puts a\\\\tb} b {puts c}"; return x}
puts [p]
