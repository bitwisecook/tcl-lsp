# POSIX zone rules with signed and long times and `J59`, zone names that
# start with a tilde, and `clock add` before the first year and at the last day.
proc row {args} {puts "$args: [catch {uplevel #0 $args} m] $m"}
foreach zone {EST5EDT,J59/2,J300 EST5EDT,J60,J300 EST5EDT,59,300 EST5EDT,60/0,J300 FOO0BAR,M3.2.0/-1,M11.1.0 FOO0BAR,J60/-0:30,J300/+100:30 FOO0BAR,J60/167,J300/-167 <-03>3<-02>,M3.5.0/-2,M10.5.0/-1 EST5EDT,J60/2:00:00,J300/-2:30:15} {
    set line {}
    foreach seconds {1704067200 1709164799 1709175600 1709251199 1709260000 1710054000 1740700000 1740780000 1729900000 1730000000 1730080000} {
        if {[catch {clock format $seconds -timezone $zone -format %z/%Z} text]} {set text error}
        lappend line $text
    }
    puts "$zone: $line"
}
foreach zone {~x ~root/UTC :~/UTC a/~x} {row clock format 0 -timezone $zone -format %Z}
foreach seconds {-70000000000 -62167219200 -62135596801 -99999999999} {
    foreach step {{1 years} {-1 years} {13 months} {-25 months}} {eval [list row clock add $seconds] $step -gmt 1}
}
foreach days {2128265844 2128265845 -2133147020 -2133147021} {row clock add 0 $days days -gmt 1}
