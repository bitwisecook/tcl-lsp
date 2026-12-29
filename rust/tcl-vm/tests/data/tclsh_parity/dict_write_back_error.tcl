proc w5 {} {set d {a 1}; dict with d {set d "a b c"}}
catch w5 m o; puts [dict get $o -errorinfo]
proc w6 {} {set d {a 1}
  dict with d {
     set d "a b c"
     break
  }
}
catch w6 m o; puts [dict get $o -errorinfo]
proc w2 {} {set d {a 1}; dict with d {set d "a b c"; error z}}
puts [catch w2 m o]; puts $m; puts [dict get $o -errorinfo]; puts [dict get $o -errorcode]
proc w3 {} {set d {a 1}; dict with d {set d "a b c"; return z}}
puts [catch w3 m o]; puts $m; foreach k {-errorinfo -errorcode} {puts [dict get $o $k]}
set d {a 1}; puts [catch {dict with d {set d "a b c"; error z}} m o]; puts $m; puts [dict get $o -errorinfo]
proc w4 {} {set d {a 1}; dict update d a x {set d "a b c"; error z}}
puts [catch w4 m o]; puts $m; puts [dict get $o -errorinfo]
proc e1 {} {set d {a 1}; dict with d {set a 2; error z}}
puts [catch e1 m o]; foreach k {-errorinfo -errorcode} {puts [dict get $o $k]}
proc e2 {} {
  set d {a 1}
  dict update d a x {
    set x 2
    error z
  }
}
puts [catch e2 m o]; foreach k {-errorinfo -errorcode} {puts [dict get $o $k]}
proc e3 {} {
  set d {a 1}
  dict with d {
    set d "a b c"
    error z
  }
}
puts [catch e3 m o]; foreach k {-errorinfo -errorcode} {puts [dict get $o $k]}
proc e4 {} {
  set d {a 1}
  dict update d a x {
    set d "a b c"
    if {1} {error z}
  }
}
puts [catch e4 m o]; foreach k {-errorinfo -errorcode} {puts [dict get $o $k]}
proc e5 {} {
  set d {a {b 1}}
  dict with d a {
    set d "a b c"
    error z
  }
}
puts [catch e5 m o]; foreach k {-errorinfo -errorcode} {puts [dict get $o $k]}
if {[package vsatisfies [info patchlevel] 8.6-]} {
    foreach p {w2 w3 w4 e3 e4 e5} {
        catch $p m o
        puts "$p [dict get $o -errorstack]"
    }
}
