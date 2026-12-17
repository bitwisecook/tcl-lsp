proc mark {n args} {set ::__cur $n; lappend ::__marks $n}
catch {rename nosuch {}}
mark 1 nosuch; nosuch
