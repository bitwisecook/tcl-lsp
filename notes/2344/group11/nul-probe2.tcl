proc hex {s} { binary scan [encoding convertto utf-8 $s] H* h; return $h }
set v "a\u0000b"
set out {}
lappend out len=[string length $v]
if {![catch {string bytelength $v} n]} {lappend out bl=$n} else {lappend out bl=none}
lappend out ct=[hex $v]
lappend out ll=[llength "a\u0000b c"] li=[hex [lindex [list $v c] 0]] l=[hex [list $v c]]
binary scan [binary format c 0] H* h2; lappend out bf=$h2
lappend out fmt=[hex [format a%cb 0]] eq=[string equal $v [format a%cb 0]]
lappend out rng=[hex [string range $v 1 1]] idx=[hex [string index $v 1]] first=[string first \u0000 $v]
lappend out split=[llength [split $v \u0000]] map=[hex [string map [list \u0000 -] $v]]
lappend out rep=[hex [string repeat \u0000 2]] rev=[expr {[catch {hex [string reverse $v]} r] ? "none" : $r}]
set a x; append a \u0000 y; lappend out app=[hex $a]
lappend out re=[regexp {a\x00b} $v] sub=[hex [regsub {\x00} $v .]]
if {[info tclversion] >= 8.5} { set d [dict create $v 1]; lappend out dk=[hex [lindex [dict keys $d] 0]] dg=[dict get $d $v] }
lappend out cf=[hex [encoding convertfrom utf-8 [binary format H* 610062]]] cfm=[expr {[catch {hex [encoding convertfrom utf-8 [binary format H* 61c08062]]} r] ? "err" : $r}]
lappend out sl=[string length [subst {a\0b}]] arr=[array set A [list $v 1]][info exists A($v)]
proc p {x} { return [string length $x] }
lappend out proc=[p $v] cat=[hex [concat $v]] join=[hex [join [list $v c] \u0000]]
lappend out up=[hex [string toupper $v]] trim=[hex [string trim "\u0000$v\u0000" \u0000]]
puts $out
puts -nonewline stdout "w:$v\n"
