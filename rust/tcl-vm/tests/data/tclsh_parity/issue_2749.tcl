# #2749: Verify Unicode 18 and tzdata 2026f against Rust data providers [open/null]
proc hash words {set h 0; foreach w $words {set h [expr {($h * 31 + $w) & 0xffffffff}]}; return $h}
set all {}; set text {}
foreach {first last} {0 0x3FF 0x660 0x6FF 0x10A0 0x10FF 0x13F0 0x13FF 0x1C80 0x1CBF 0x2000 0x206F 0x2160 0x2189 0x3000 0x3003 0xA7C0 0xA7FF 0xAB60 0xAB7F 0xFE20 0xFE50 0xFEF0 0xFF5F 0x10400 0x1045F 0x10D40 0x10D8F 0x1E920 0x1E95F} {
    if {$first > 0xffff && $tcl_version < 9.0} break
    for {set c [expr {$first}]} {$c <= $last} {incr c} {set s [format %c $c]; lappend all $c $s; append text $s}
}
foreach class {alpha alnum control digit lower upper space punct graph print wordchar} {
    set hits {}
    foreach {c s} $all {if {[string is $class $s]} {lappend hits $c}}
    puts "$class [llength $hits] [hash $hits]"
}
foreach op {toupper tolower totitle} {
    set hits {}
    foreach {c s} $all {if {[set t [string $op $s]] ne $s} {lappend hits $c [scan $t %c]}}
    puts "$op [llength $hits] [hash $hits]"
}
foreach re {{[[:alpha:]]+} {[[:cntrl:]]+} {[[:digit:]]+} {[[:space:]]+} {[[:print:]]+} {\w+} {\m\w} {(?i)[[:lower:]]+} {(?i)[\u03b1-\u03c9]+}} {
    set hits {}
    foreach span [regexp -all -inline -indices $re $text] {eval lappend hits $span}
    puts "$re [llength $hits] [hash $hits]"
}
foreach {re c} {\u03c2 \u03a3 \u03a3 \u03c2 \u00df \u1e9e \u1e9e \u00df \u0131 I I \u0131 i \u0130 \u0130 i \u01c6 \u01c5 \u212a k k \u212a \u017f s [^\u03c2] \u03a3 \u10d0 \u1c90 \ua7dc \u019b} {
    set s [subst $c]
    set r [subst -nocommands $re]
    puts "$re $c [regexp -nocase $r $s] [regexp -nocase $r $s all] [regexp -nocase -all $r $s] [regsub -nocase $r $s {} out] [string equal -nocase $r $s] [string match -nocase $r $s] [string map -nocase [list $r x] $s]"
}
puts [regexp -nocase {^(.)\1$} \u03c3\u03a3][regexp -nocase {^(.)\1$} \u03c2\u03a3]
set words {}; foreach c {\u10d0 \u1c90 \u10d1 \u1c91 \ua7ce \ua7cf \u01c4 \u01c5 \u01c6 \u00c9 \u00e9 E e z} {lappend words [subst $c]1}
foreach opts {{-dictionary} {-ascii}} {set o {}; foreach w [eval lsort $opts [list $words]] {scan $w %c n; lappend o $n}; puts $o}
puts "[string wordend "a\u203fb\u0301c" 0] [string wordstart "a\u203fb\u0301c" 2] [string wordend "\u0663\u0664 x" 0]"
