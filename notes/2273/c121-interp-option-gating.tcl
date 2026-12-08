puts [catch {interp bgerror {}} m]$m; puts [catch {interp debug {}} m]$m; puts [catch {interp limit {} commands} m]$m;puts [catch {interp set {} x 1} m]$m
