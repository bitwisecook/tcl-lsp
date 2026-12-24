# Every command that takes or gives a character index counts characters as the release does.
proc codes {text} {
    set codes {}
    foreach character [split $text {}] {lappend codes [scan $character %c]}
    return $codes
}
set clef 𝄞
set text a${clef}b
puts [list length [string length $clef] [string length $text]]
foreach index {0 1 2 3 4 5 end end-1} {
    puts [list index $index [codes [string index $text $index]]]
}
puts [list first [string first b $text] [string first $clef $text] [string first b $text 2]]
puts [list last [string last b $text] [string last a $text 3] [string last $clef $text]]
puts [list range [codes [string range $text 1 2]] [string length [string range $text 1 end]]]
puts [list replace [codes [string replace $text 1 1 Z]] [codes [string replace $text 1 1]]]
puts [list map [codes [string map {b Z} $text]]]
puts [list regexp [regexp -indices -inline b $text] [regexp -indices -inline . $clef]]
puts [list regexp [regexp -indices -all -inline {[ab]} $text$text]]
foreach start {1 2 3 4 5 6} {
    puts [list start $start [regexp -start $start -indices -inline b $text]]
    puts [list regsub $start [regsub -start $start -all {b} $text$text X result] [codes $result]]
}
puts [list words [string wordend "a $clef b" 2] [string wordstart "ab$clef cd" 1]]
puts [list is [string is alpha -failindex at "ab${clef}1"] $at]
puts [list case [codes [string toupper $text 0 1]] [codes [string totitle $text]]]
puts [list compare [string compare -length 2 a$clef a${clef}b] [string equal -length 1 $clef b]]
puts [list trim [string length [string trim $text ab]]]
puts [list split [llength [split $text {}]] [llength [split $text $clef]]]
