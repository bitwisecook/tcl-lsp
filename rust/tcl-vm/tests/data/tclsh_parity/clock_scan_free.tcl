# Free-form clock scan: what each release's tclGetDate.y takes, and how it
# moves dates. 8.5 and 8.6 add the relative items with their `clock add`.
proc attempt {command} {
    if {[catch {uplevel #0 $command} result]} {
        set result "error: $result"
    }
    puts "$command: $result"
}
foreach input [list \
    {} 3692 1560 12 2460 1:61 24:00 {13:00 pm} {10 p.m.} {10 a.m} \
    {june 8573} {Jan 2024} {august 32} {feb 30 2001} 13/45/2001 {5 sept. 2001} \
    {1 jan 38} {1 jan 39} {1 jan 69} {july 4 4:05 99} {1 jan 2 feb} \
    {12:30 -0500} 12:30-0500 12:30:15-0500 +5 {-5 days} {-5071084 second} \
    {2000-01-01 gmt} 2000-01-01T12:30:40 {20000101 123040} \
    20000101T12:30:40 20000101mst12:30:40 {20000101 a 123040} \
    {stardate 78245.5} epoch now today {tomorrow 5 pm} {2 tomorrow} noon \
    last {100 last} {5 pm last} {12 this week} {last friday} {next friday} \
    {+2 tuesday} {-2 tuesday} tuesday, {next march} {next 3 march} {last march} \
    {1 year 2 days ago 3 hours} {3000000 hours} {12 fortnights ago} \
    {10:00 11:00} {est gmt} {mon tue} {next may next june} {est dst} {edt dst} \
    {17 s} {17 s 3} {17 nst} {17 akst} {17 cadt} {17 x} {17 e.s.t.} \
    {(half (done) 10:00} {(a (b)) 10:00 } 12:30\u00e95 {10:00 , 5} \
    {99999 hours 99999 hours 99999 hours 99999 hours 99999 hours 99999 hours
        99999 hours 99999 hours 99999 hours 99999 hours 99999 hours 99999 hours} \
] {
    attempt [list clock scan $input -base 1000000000 -gmt 1]
}
set env(TZ) EST5EDT,M4.1.0,M10.5.0
foreach input {
    {} 3:30 {1 month} {6 months} {30 weeks} {next sunday} {last october}
    {next march} {2001-04-01 2:30} {12:30 pst} {1 month pst}
    {29 feb 2000 1 year} {31 aug 2001 1 month} {1 day 00:30}
} {
    attempt [list clock scan $input -base 1000000000]
}
if {[info tclversion] >= 8.5} {
    foreach {base input} {
        -12219292800 {next January}
        -12219292800 {00 last month}
        -12219292800 {yesterday 10/18}
        1000000000 {3 353 years ago +5 weeks}
        -70000000000 {1 year}
        -70000000000 {july 4}
    } {
        attempt [list clock scan $input -base $base -gmt 1]
    }
}
if {[info tclversion] == 8.5 || [info tclversion] == 8.6} {
    foreach arguments {
        {1706659200 1 month} {4190083911 -2313 years} {1000000000 -5000 months}
        {-12219292800 -1 day} {-12218256000 0 months}
        {-70000000000 1 year} {0 4294967295 days}
        {0 4294967296 days} {0 -4294967296 seconds}
    } {
        attempt [concat clock add $arguments -gmt 1]
    }
}
