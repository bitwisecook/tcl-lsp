# 8.4 reads and writes dates with C's localtime and strftime: a zone's rules
# never end, %z has no seconds, and an unknown TZ is UTC by another name.
if {[info tclversion] == 8.4} {
    foreach zone {
        Europe/Paris :America/New_York Asia/Kolkata EST5EDT,M4.1.0,M10.5.0
        CET-1CEST,M3.5.0,M10.5.0/3 AEST-10AEDT,M10.1.0,M4.1.0/3 XYZ-3 Nowhere
    } {
        set env(TZ) $zone
        foreach seconds {
            154461042651 154476000000 5000000000 200000000000 270000000000
            30000000000000 30000010000000 -1000000000 -3000000000
        } {
            puts "$zone $seconds:\
                [clock format $seconds -format {%Y-%m-%d %R %Z %z}]"
        }
        puts "$zone: [clock scan {1 july 2030 12:00}]"
    }
}
