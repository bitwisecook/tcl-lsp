proc ldset {varList to default} {
    foreach var $varList {
        upvar $var variable
        set variable $default
    }
}
proc infoErrorProc {body} {
    ldset {opts msg} -to {}

    if {[llength $opts]} {
        append msg "some text"
    }

    set r $msg
    return $r
}
puts [infoErrorProc "a\nb"]
puts [infoErrorProc ""]
