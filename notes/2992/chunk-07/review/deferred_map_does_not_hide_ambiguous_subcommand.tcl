proc ::value {key} { return $key }
proc setup {} { namespace ensemble configure ::dict -map {i ::value} }
catch {dict i sample}
