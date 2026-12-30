# A built-in ensemble runs whatever command stands at its member's name.
if {[info tclversion] < 8.5} {puts none; exit}
proc unknown args {error "invalid command name \"[lindex $args 0]\""}
proc show {label script} {puts "$label: [catch {uplevel #0 $script} m] $m"}
proc body {} {string length abc}
proc abbr {} {string len abc}
proc sub {} {return [string length abc]}
proc ex {} {expr {[string length abc] + 1}}
proc inf {} {set x 1; info exists x}
proc di {} {set d {a 1}; dict get $d a}
proc diset {} {dict set d a 1; set d}
proc arr {} {set a(1) 2; array exists a}
proc nsc {} {namespace current}
proc sm {} {string map {a b} abc}
set all {{string length abc} body abbr sub ex inf di diset arr nsc sm {string toupper a} {file join a b} {binary format c 65} {namespace eval :: {set ::z 1}}}
proc run {} {global all; foreach s $all {show $s $s}}
puts "== before"; run
foreach m {string::length info::exists dict::get dict::set array::exists namespace::current string::map string::toupper file::join binary::format namespace::eval} {
 if {[info commands ::tcl::$m] eq {}} {puts "no $m"; continue}
 puts "== renamed $m"
 rename ::tcl::$m ::old
 run
 show origin {namespace origin ::old}
 show old {old}
 proc ::tcl::$m args {return "mine:[llength $args]"}
 puts "== replaced $m"; run
 rename ::tcl::$m {}
 puts "== deleted $m"; run
 rename ::old ::tcl::$m
 puts "== restored $m"; run
}
puts "== alias member"
if {[info commands ::tcl::string::length] ne {}} {
rename ::tcl::string::length ::old
interp alias {} ::tcl::string::length {} ::string toupper
run
interp alias {} ::tcl::string::length {}
rename ::old ::tcl::string::length
run
puts "== swapped"
rename ::tcl::string::tolower ::tl; rename ::tcl::string::toupper ::tcl::string::tolower; rename ::tl ::tcl::string::toupper
puts [string tolower aB][string toupper aB]
}
if {[info commands ::oo::class] ne {}} {puts [info object isa class ::oo::class]; proc io {} {info class superclasses ::oo::class}; puts [io]}
puts "== clock"
if {[info tclversion] > 8.5} {
 proc now {} {clock seconds}
 rename ::tcl::clock::seconds ::old
 show clock {clock seconds}; show now now
 proc ::tcl::clock::seconds args {return "mine $args"}
 show clock {clock seconds}; show now now
 proc ::tcl::clock::format args {return "mine $args"}
 show format {clock format 5}
}
