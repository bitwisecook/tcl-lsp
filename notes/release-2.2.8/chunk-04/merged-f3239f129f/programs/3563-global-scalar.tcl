proc fill {c} {global code; set code [gets $c]}
proc use {} {global code; eval $code}
