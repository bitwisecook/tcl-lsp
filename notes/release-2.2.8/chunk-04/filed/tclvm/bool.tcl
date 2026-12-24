set m {1 + 0}; puts [catch {if {$m} {puts z}} e]:$e; puts [catch {expr {!$m}} e]:$e; puts [catch {expr {$m && 1}} e]:$e; puts [catch {while $m {}} e]:$e
