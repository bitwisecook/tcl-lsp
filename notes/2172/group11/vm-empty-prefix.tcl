proc show {label script} {
    catch {uplevel #0 $script}
    puts "$label: [string map [list \n { | }] $::errorInfo]"
}
show uplevel-first {set y "a"b}
show uplevel-after {set p 1; set y "a"b}
catch {eval {set y "a"b}}
puts "eval-first: [string map [list \n { | }] $::errorInfo]"
proc p {} {set y "a"b}
catch p
puts "proc-first: [string map [list \n { | }] $::errorInfo]"
