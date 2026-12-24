puts [catch {expr {08 && 0}} m]:$m; puts [catch {expr {"08" && 0}} m]:$m; puts [catch {if {"08"} {}} m]:$m
