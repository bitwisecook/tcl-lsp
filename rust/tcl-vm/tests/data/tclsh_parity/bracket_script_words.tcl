# A bracketed script of several lines or commands may hold a brace that does
# not balance, because a quoted word gives it no meaning.
set s [list "é {"
]
puts [string length $s],[string length [lindex $s 0]]
set s [list "é }"
]
puts [string length $s],[string length [lindex $s 0]]
set s [set a "x {"; set b "y }"; list $a $b]
puts $s
set s [list "p {" "q"
    ]
puts [llength $s]
proc several {} {
    set k [set a "x \}\{"; set b "é \}"
        list $a [string length $b]]
    return $k
}
puts [several]
proc continued {} {
    return [set a "x\
        y \{"; string length $a]
}
puts [continued]
proc quoted {} "puts \"\\\{ é\\\}\\\{\"; return \[string length \"\\\{\"\n\]"
puts [string length [info body quoted]],[catch quoted out],$out
puts [catch "set s \[list \"p \{\"\n    error boom\]" msg],$msg
puts $errorInfo
