# #3505: TclVM miscompile: an escaped space at the end of a nested command is read as a backslash (`[split $line \ ]`) (2.2.8)
proc id x {return $x}
proc p {line} {return [llength [split $line \ ]]}
proc s {x} {return [join $x \	]}
puts [p "a b c"]
puts [s {a b}]
proc words {v} {
    array set a {k K}; set {o p} O
    list [id b\ ] [id $v\ ] [id ${o p}\ ] [id $a(k)\ ] [id [id c]\ ] [id \ ] [id b\;] [id b\]] [id "x"] [id \n] [id b\  ] "[id b\ ]|" [id [id d\ ]]
}
puts [words V]
puts [id \ ]|[id b\ ]|
puts [expr {[string length [id b\ ]]}]
set l {}; foreach x {1 2} {lappend l [id $x\ ]}; puts $l
