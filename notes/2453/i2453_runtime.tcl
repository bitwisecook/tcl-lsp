lappend auto_path [lindex $argv 0]
package require bibtex
proc handle {args} {}
proc rec {args} {}
set o [string range -recordcommandxx 0 13]
puts "o=$o"
puts [list literal [catch {::bibtex::parse -command handle -recordcommand rec} m] $m]
puts [list proven  [catch {::bibtex::parse -command handle $o rec} m] $m]
