
oo::class create Alpha {
 variable cnt
 constructor args {set cnt 3}
 method Hid {} {puts h}
 method Zed {} {puts z}
 export Zed
 method ping {} {oo::objdefine [self] method extra {} {my Hid}; [self] extra}
 method pong {{x 1}} {my Hid}
 method sum args {incr cnt; puts $cnt}
 forward fwd my ping
}
oo::define Alpha method late {} {foreach cnt {1 2} {}; puts $cnt}
[Alpha new] late
oo::define Alpha {
 method old {} {puts old}
 renamemethod old newer
}
[Alpha new] newer
