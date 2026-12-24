proc f {p} {if 0 {puts $b}; set b 5; if {$p} {return $b}; if {$b > 3} {puts big}; return $b}
proc g {p} {set z 0; if {$z} {puts $b}; set b 5; if {$p} {return $b}; if {$b > 3} {puts big}; return $b}
proc h {p} {set b 5; if {$p} {return $b}; return $b}
