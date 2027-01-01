# ::tcl::unsupported::clock::configure: new in 9.0, without -init-complete in
# 9.1. What it sets bounds the scans.
proc attempt args {
    puts [catch {uplevel #0 $args} result]:$result
}
proc configure args {
    eval [linsert $args 0 attempt ::tcl::unsupported::clock::configure]
}
configure
if {[info tclversion] >= 9.0} {
    foreach option {
        -default-locale -clear -year-century -century-switch -min-year -max-year
        -max-jdn -validate -init-complete -setup-tz
    } {
        configure $option
    }
    configure -m 1
    configure -validate maybe
    configure -min-year x
    configure -min-year 4294967295
    configure -min-year
    configure -min-year 4294967296
    configure -max-jdn x
    configure -min-year 2000 -max-year
    configure -year-century 0x7d0 -century-switch 0x26
    configure -century-switch
    configure -validate 0
    configure -validate
    configure -clear x -min-year
    configure -max-jdn 2450000.5
    attempt clock scan 2450000 -format %J -gmt 1
    attempt clock scan 2450002 -format %J -gmt 1
    configure -max-jdn 5373484.499999994
    configure -validate 1 -min-year 1990 -max-year 2050 -century-switch 50
    foreach {input format} {
        1/1/49 {} 1/1/50 {} 2060-01-01 {} 49-1-1 %y-%N-%d 51-1-1 %y-%N-%d
        1980-1-1 %Y-%N-%d 1980-W01-1 %G-W%V-%u
    } {
        set call [list clock scan $input -gmt 1]
        if {$format ne ""} {lappend call -format $format}
        eval [linsert $call 0 attempt]
    }
    attempt clock scan 2060-01-01 -gmt 1 -validate 0
    configure -validate 0
    attempt clock scan 2060-02-31 -gmt 1
    attempt clock scan 2060-02-31 -gmt 1 -validate 1
    attempt clock add 0 -100 years -gmt 1
    interp create child
    puts [child eval {::tcl::unsupported::clock::configure -min-year}]
}
