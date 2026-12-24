import sys;sys.path.insert(0,'../w299');import val
E={'br1':'{$k} + 1','bare':'$k + 1','br':'{$k + 1}','q':'"$k + 1"','par':'($k) + 1','two':'{$k} + {$j}','mix':'$j + {$k}','fn':'int({$k})','ifm':'{$k}'}
P={}
for k,e in E.items():
    P[k+'.proc']=f'proc p {{n}} {{set k $n; set j 2; puts [expr {e}]; set k 9; return $k}}\nputs [p 4]'
    P[k+'.const']=f'proc p {{}} {{set k 3; set j 2; puts [expr {e}]}}\np'
    P[k+'.top']=f'set k 3; set j 2\nputs [expr {e}]\nset k 5\nputs $k'
    P[k+'.last']=f'proc p {{n}} {{set k [string length $n]; set j 2; return [expr {e}]}}\nputs [p abc]'
P['if']='proc p {n} {set k $n; if {$k} {puts y}; set k 2; return $k}\nputs [p 1]'
P['if2']='proc p {n} {set k $n; if $k>1 {puts y}; set k 2; return $k}\nputs [p 1]'
val.go(P,sys.argv[1:],('8.6','9.0'))
