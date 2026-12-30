if {[info tclversion] < 8.5} {puts skipped; return}
proc t b {puts [list [catch {uplevel #0 $b} r] $r]}
t {encoding dirs [list /a "/b c"]}
t {encoding dirs}
t {encoding dirs \{x}
if {[info tclversion] >= 8.6} {puts $::errorCode}
t {encoding dirs a b}
t {encoding dirs}
t {encoding dirs {}}
t {encoding dirs}
