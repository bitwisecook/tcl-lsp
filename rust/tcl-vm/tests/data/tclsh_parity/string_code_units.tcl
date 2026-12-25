# The characters each release counts in a string (#2672). 8.4 and 8.5 hold
# UTF-16 code units and never join two of them; 8.6 reads a surrogate pair as
# one character where it classifies, reverses or scans; 9.x keeps
# the halves apart and holds other characters whole.

proc codes value {
    set result {}
    foreach char [split $value {}] {
        lappend result [scan $char %c]
    }
    return $result
}

proc show {label script} {
    if {[catch {uplevel #0 $script} result]} {
        puts "$label: error"
        return
    }
    set codes {}
    for {set i 0} {$i < [string length $result]} {incr i} {
        lappend codes [scan [string index $result $i] %c]
    }
    puts "$label: $codes"
}

proc at {value index} {string index $value $index}

foreach {name text} {
    escapes "a\ud83d\ude00b"
    letter "a\ud801\udc28b"
} {
    set s [subst $text]
    puts "== $name [string length $s] [codes $s]"
    set high [string index $s 1]
    set low [string index $s 2]
    show index {string index $s 1}
    show compiled {at $s 2}
    show end {string index $s end-1}
    show range {string range $s 1 2}
    show half {string range $s 0 1}
    show reverse {string reverse $s}
    show replace {string replace $s 1 1 X}
    show joined {set j $high; append j $low}
    show list {lindex [list $high $low] 1}
    show first {string first $low $s}
    show last {string last $high $s}
    show compare {string compare $high $low}
    show nocase {string compare -nocase $s $high}
    show equal {expr {$high eq [string index $s 1]}}
    show loose {expr {$high == "a"}}
    show less {expr {$high < "a"}}
    show map {string map [list $high Q] $s}
    show upper {string toupper $s}
    show title {string totitle $s 1 2}
    show match {string match a??b $s}
    show match3 {string match a?b $s}
    show set {string match "a\[$high]*" $s}
    show precision {format %.2s $s}
    show width {format %3s| $high}
    show char {format %c 55357}
    show split {llength [split $s $high]}
    show pieces {llength [split $s {}]}
    show search {lsearch [split $s {}] b}
    show sort {llength [lsort -unique [split $s {}]]}
    show array {set A($high) 5; set A($high)}
    show trim {string trim $s ab}
    show wordend {string wordend $s 0}
    show wordstart {string wordstart $s 3}
    show scan {scan $s a%c%n}
    show scanned {lindex [scan $s %2s] 0}
    show regexp {regexp -inline {a(.)} $s}
    show regsub {regsub -all $high $s <&>}
    foreach class {alnum alpha ascii digit graph print space upper wordchar} {
        puts "$class [string is $class $high] [string is $class $low]"
    }
    show letters {list [string is alpha $s] [string is lower $s]}
    show same {string equal -nocase $s [string toupper $s]}
    show failindex {string is alpha -failindex where $s; set where}
}
