# Character classes, case conversions and default white space come from the
# release's own Unicode tables (#2998).
proc code {char} {
    scan $char %c n
    format %04X $n
}
set points {
    85 A0 AD B5 DF E0 130 149 1C5 1F3 23A 250 345 37F 3F4 526 528 5D0 605 61C
    660 1040 10D0 10FB 1680 180E 1C89 1C90 1D79 1E9E 1F88 1FB3 1FBC 2000 200B
    2028 202F 203F 2040 2054 205F 2060 2126 2160 2C2F 2C65 3000 A7AE A7DD AB4B
    AB70 ABF0 D7B0 E000 FB01 FE33 FEFF FF10 FF21 FF3F FFFD
}
foreach point $points {
    set char [format %c [expr "0x$point"]]
    set is {}
    foreach class {alnum alpha control digit graph lower print punct space upper wordchar} {
        append is [string is $class -strict $char]
    }
    set re {}
    foreach class {alnum alpha cntrl digit graph lower print punct space upper} {
        append re [regexp "^\[\[:$class:\]\]\$" $char]
    }
    append re [regexp {^\w$} $char][regexp {^\s$} $char][regexp {^\d$} $char]
    puts "$point $is $re [code [string toupper $char]] [code [string tolower $char]] [code [string totitle $char]] [string length [string trim $char]] [scan ${char}7 %d]"
}

# A bracket or a literal takes in every case variant of what it lists.
foreach {pattern text} {
    \u0130 i i \u0130 \u212A k k \u212A \[\u0130\] i \[\u01C4-\u01C5\] \u01C6
    \u1E9E \u00DF \u00DF \u1E9E \u03F4 \u03B8 {\[A-Z\]} \u017F \u023A \u2C65
} {
    set pattern [subst -nocommands -novariables $pattern]
    set text [subst -nocommands -novariables $text]
    puts [list [regexp -nocase "^(.)$pattern\$" x$text] [regexp -nocase "^(.)$pattern\\1\$" $text$text$text] \
        [string match -nocase $pattern $text] [string equal -nocase $pattern $text]]
}
puts [regexp -nocase "^(\u0130)\\1\$" "\u0130i"]
puts [string equal [string map -nocase [list \u00C9 e \u0130 I] "\u00E9\u00C9i\u0130x"] eeIIx]
puts [lsort -dictionary [list \u00C9b \u00E9a \u00C9c]]
puts [string totitle "\u10D0\u1C90x"]
puts [string wordend "a\u203Fb c" 0][string wordstart "a \uABF0b" 3]
puts [regexp {\ma\u203Fb\M} "a\u203Fb"][regexp {a\M} "a\u203F"]
puts [list [expr "\v7"] [expr "7\f+\v1"]]
