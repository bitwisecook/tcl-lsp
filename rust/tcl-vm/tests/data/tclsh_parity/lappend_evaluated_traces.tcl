# Which traces lappend fires in a script evaluated inside a procedure; 9.1 differs.
proc T args {lappend ::log [lindex $args end]}
proc p {s} {set ::log {}; uplevel #0 $s; puts $::log}
set l {}; trace add variable l {read write} T
proc a {} {global l; set ::log {}; eval {lappend l z}; puts $::log}
proc b {} {global l; set ::log {}; lappend l z; puts $::log}
proc c {} {global l; set ::log {}; lappend l z y; puts $::log}
proc d {} {global l; set ::log {}; eval lappend l z; puts $::log}
proc e {} {global l; set ::log {}; set s {lappend l z}; eval $s; puts $::log}
proc f {} {global l; set ::log {}; eval {append l z}; eval {incr ::zz}; puts $::log}
proc g {} {global l; set ::log {}; if 1 {lappend l z}; catch {lappend l q}; puts $::log}
a;b;c;d;e;f;g
p {lappend l z}
p {eval {lappend l z}}
