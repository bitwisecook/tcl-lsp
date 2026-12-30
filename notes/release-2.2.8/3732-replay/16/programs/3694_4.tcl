namespace eval n {puts [catch {proc {} {} {}; namespace eval {} {}} m]:$m}
