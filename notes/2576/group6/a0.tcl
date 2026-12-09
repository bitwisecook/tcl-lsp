proc ldset {varList to default} {
    foreach var $varList {
        upvar $var variable
        set variable $default
    }
}
proc infoErrorProc {body} {
    ldset {opts msg} -to {}

    foreach line [split $body "\n"] {
        lappend opts [string trim $line]
    }

    if {[llength $opts]} {
        append msg "some text"
    }

    return $msg
}
puts [infoErrorProc "a\nb"]
puts [infoErrorProc ""]
