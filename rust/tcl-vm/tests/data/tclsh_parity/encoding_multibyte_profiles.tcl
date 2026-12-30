# How each 9.x profile reads and writes what a two-byte, escape or wide
# encoding cannot hold, and the index `-failindex` stores (#2997).
if {[info tclversion] < 9} {return}
proc chars s {
    set out {}
    foreach char [split $s {}] {append out [format %x. [scan $char %c]]}
    return $out
}
proc report {what direction profile encoding value shown} {
    if {[catch {encoding $direction -profile $profile $encoding $value} result]} {
        puts "$what: $result ($::errorCode)"
        encoding $direction -profile $profile -failindex at $encoding $value
        puts "$what: up to $at"
    } else {
        puts "$what: [{*}$shown $result]"
    }
}
foreach profile {strict tcl8 replace} {
    foreach encoding {
        shiftjis jis0208 euc-jp iso2022-jp iso2022-kr
        utf-16 ucs-2 utf-32le cesu-8
    } {
        foreach bytes {
            41 8140 818041 b0 1b24423021 1b2458 1b2442ffff 0041 d83dde00
            d83d0041 de00 0001f600 00110000 41000000d8 eda0bdedb880 c080
        } {
            report "$profile from $encoding $bytes" convertfrom $profile \
                $encoding [binary decode hex $bytes] chars
        }
        foreach string [list A\u3042\u4e9c \uac00Z a\ud800b a\U1f600b \0 \ufffd] {
            report "$profile to $encoding [chars $string]" convertto $profile \
                $encoding $string {binary encode hex}
        }
    }
}
