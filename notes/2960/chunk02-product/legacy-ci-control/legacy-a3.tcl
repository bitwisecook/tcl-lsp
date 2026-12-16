proc ldset {varList to default} {
    foreach var $varList {
        upvar $var variable
        set variable $default
    }
}
proc infoErrorProc {body} {
    ldset {opts} -to {}
    if {[llength $opts]} {
        append msg "some text"
    }
    return $msg
}
puts [infoErrorProc "a\nb"]
puts [infoErrorProc {}]
