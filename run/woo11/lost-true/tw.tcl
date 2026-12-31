oo::class create C {method other {} {}}
C destroy
oo::class create C {method k {} {}}
catch {oo::define C {constructor {} {oo::objdefine [self] method z {} {}}}}
C z
