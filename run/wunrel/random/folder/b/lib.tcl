
oo::class create Alpha {
 variable cnt
 constructor args {set cnt 3}
 method Hid {} {puts h}
 method Zed {} {puts z}
 export Zed
 method ping {} {puts [expr {[string length [self method]] > 0}]}
 method pong {{x 1}} {set [my varname cnt] 9; puts $cnt}
 method sum args {after 0 [namespace code {my Hid}]; update}
}
oo::define Alpha {
 method old {} {puts old}
 renamemethod old newer
}
[Alpha new] newer
