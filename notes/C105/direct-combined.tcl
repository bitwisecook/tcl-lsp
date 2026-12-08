set item word
set spelling [list $item 123]
set setterList [string match {value is a list *} [::tcl::unsupported::representation [info script $spelling]]]
set getterPath [string match {value is a path *} [::tcl::unsupported::representation [info script]]]
set inputPath [string match {value is a path *} [::tcl::unsupported::representation $spelling]]
set frame [info frame 0]
puts [list $setterList $getterPath $inputPath [info script] [file tail [dict get $frame file]]]
