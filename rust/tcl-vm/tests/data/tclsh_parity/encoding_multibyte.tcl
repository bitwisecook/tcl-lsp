# The two-byte and escape encodings of `library/encoding`, both ways: whole
# characters, lone and paired lead bytes, designators and characters a table
# lacks (#2997).
proc chars s {
    set out {}
    foreach char [split $s {}] {append out [format %x. [scan $char %c]]}
    return $out
}
proc report {what script} {
    global errorCode
    if {[catch {uplevel 1 $script} result]} {
        puts "$what: error $result ($errorCode)"
    } else {
        puts "$what: $result"
    }
}
foreach encoding {
    shiftjis euc-jp gb2312 big5 cp949 jis0208 iso2022-jp iso2022-kr iso2022
} {
    foreach bytes {
        41 5c7e 81 8140 8180 8ea18140 b0a1 2121 212141 00
        1b244230211b2842 1b2442302142411b2842 1b284a5c 1b2442 1b2458 1b
        1b2429430e30210f41
    } {
        report "from $encoding $bytes" {
            chars [encoding convertfrom $encoding [binary format H* $bytes]]
        }
    }
    foreach string [list A \\~ A\u3042B \u4e9c \uac00 \u00a5 \u20ac \u4e02 \u3042\uac00\u4e02Z "\u3042\n" \u0000] {
        report "to $encoding [chars $string]" {
            binary scan [encoding convertto $encoding $string] H* bytes
            set bytes
        }
    }
}
