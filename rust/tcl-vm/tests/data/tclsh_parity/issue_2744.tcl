# #2744: clock scan's word zones, overflow checks and zone rules in Tcl 9.0.5 [open/null]
if {$tcl_version < 9.0} {puts skipped; exit}
proc t s {puts "$s => [catch $s m] [string map {\n /} $m]"}
foreach x {{4294967297 days} {2147483648 days} {9999999999 years} {99999999999999999 seconds} {2026-13-01} {4294967298-01-01} {4294969322-03-04} {4294967306:10} {10:4294967306} {10:10:4294967306} {Mar 4294967300} {4294967300 Mar 2026} {3000000000 months ago} {1000000000000 weeks} {4294967297 monday} {999999999999 fortnight} {5000000000 hours} {99999-01-01} {9223372036854775807 seconds} {9223372036854775808 seconds} {3 months 4294967296 days} {2147483647-01-01} {-1 day} {12/31/4294969322} {4294967299/3/2026} {stardate 1.1} {Stardate 99999999999.5} {1000000 years} {10000000000 months}} {t "clock scan [list $x] -base 1790000000 -gmt 1"}
foreach {f x} {%s 99999999999999999999 %Y-%m-%d 4294967298-01-01 %J 99999999999 %j-%Y 4294967297-2026 %Y 2147483647 %C 4294967296 %H:%M 4294967297:3} {t "clock scan $x -format $f -gmt 1"}
foreach u {1000000000000 4294967297 2147483648 9223372036854775807 -4294967297} {foreach k {day month year week hour second weekday} {t "clock add 1790000000 $u $k -gmt 1"}}
foreach T {67767976233532799 67768036191676799 67768036191676800 9000000000000000000 -67768040609740800 -9000000000000000000 99999999999999} {t "clock format $T -gmt 1 -format {%Y-%m-%d %H:%M:%S %j %G-%V-%u %s %J}"}
foreach z {EST5EDT,M3.2.0/-1,M11.1.0/25 EST5EDT,M3.2.0/-1:30,M11.1.0/26:15 {<-02>2<-01>,M3.5.0/-1,M10.5.0/0} EST5EDT,J59,J300 EST5EDT,J60/0,J300 EST5EDT,58,300/3 EST5EDT,59,300 AAA3BBB2,J1/0,J365/23 EST5EDT,M3.2.0/+2,M11.1.0/+2 EST5EDT,M3.2.0/167,M11.1.0/-167} {
 foreach T {1709168400 1709254800 1709182799 1709269199 1772600000 1772934000 1772960000 1793500000 1793600000 1793690000 1793700000 1774742400 1774656000} { t "clock format $T -timezone $z -format {%m-%d %H:%M %Z %z}" }
}
foreach s {{2026-03-04 10:11:12 +0530} {10:00 IST} {2026-03-04 10:00 NST} {2026-03-04 10:00 NDT} {2026-03-04 10:00 NFT} {2026-03-04 10:00 IT} {2026-03-04 10:00 JT} {2026-03-04 10:00 CAST} {2026-03-04 10:00 CADT} {2026-03-04 10:00 EST} {2026-03-04 10:00 GMT-2} {yesterday noon} {next monday} {2 weeks ago} {Feb 30 2026} {31 december 1969 23:59} {25:61}} {
    t "clock scan [list $s] -base 1790000000 -gmt 1"
}
foreach z {+0530 <+0330>-3:30 EST5EDT CET-1CEST,M3.5.0,M10.5.0/3} {
    foreach T {0 1700000000 1790000000} {t "clock format $T -timezone $z -format {%Y-%m-%d %H:%M:%S %Z %z}"}
}
