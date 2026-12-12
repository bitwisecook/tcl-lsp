rename catch originalCatch
proc catch {body} {puts ignored}
catch {puts [string le abc]}
