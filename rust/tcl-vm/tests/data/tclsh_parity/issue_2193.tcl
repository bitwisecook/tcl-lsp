# #2193: tclvm: a qualified interp alias under a new parent namespace is not dispatchable
interp alias {} ::fresh::alias {} list
puts [list [namespace exists ::fresh] [namespace which -command ::fresh::alias] [catch {::fresh::alias value} result] $result]
