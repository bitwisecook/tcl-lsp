import sys;sys.path.insert(0,'../w299');import val
B={'set':'set x $n','setc':'set x 5','expr':'expr {$n+1}','incr':'set y $n; incr y','app':'set y a; append y $n','call':'f $n','lap':'lappend l $n','ret':'set x [f $n]','two':'puts hi; set x $n','lin':'list $n 1'}
H={'ok':'on ok r {puts $r}','okv':'on ok {r o} {puts $r}','okret':'on ok r {return $r}','fin':'on ok r {puts $r} finally {puts f}','both':'on error e {puts e$e} on ok r {puts $r}'}
P={}
for b,B1 in B.items():
    for h,H1 in H.items():
        P[f'{b}.{h}.proc']=f'proc f x {{return <$x>}}\nproc p n {{try {{{B1}}} {H1}\nreturn z}}\nputs [p 4]'
        P[f'{b}.{h}.res']=f'proc f x {{return <$x>}}\nproc p n {{try {{{B1}}} {H1}}}\nputs [p 4]'
    P[f'{b}.val']=f'proc f x {{return <$x>}}\nproc p n {{set r [try {{{B1}}} on error e {{puts $e}}]; return $r}}\nputs [p 4]'
    P[f'{b}.last']=f'proc f x {{return <$x>}}\nproc p n {{try {{{B1}}} on error e {{puts $e}}}}\nputs [p 4]'
    P[f'{b}.catch']=f'proc f x {{return <$x>}}\nproc p n {{catch {{{B1}}} r; return $r}}\nputs [p 4]'
V=sys.argv.pop();val.go(P,sys.argv[1:],(V,))
