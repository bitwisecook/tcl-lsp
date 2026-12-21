proc {system model} {} {{model ""}} {
	if {$model ne ""} { return $model }
	if {[catch {set fp [open /etc/model r]}]} {
		set model {HD[R]}
	} else {
		set model [string trim [read $fp]]
		close $fp
	}
	return $model
}
