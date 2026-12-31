import sys;sys.path.insert(0,'/mnt/project-files/release-2.2.8/wact')
import gen
src=open(gen.__file__).read()
P={'a':'proc p {} {puts [info level]}\nset t 1\nputs a\np\nputs b\n','b':'proc p {} {\n  puts [info level]\n  return 1\n}\nset t 1\nputs [p]\nputs b\n','c':'proc p {} {puts [info level]; return 1}\nputs a\nputs [p]\nputs b\n','d':'proc f {n} {upvar 1 $n x; return $x}\nproc p {} {set t 3; puts [f t]; puts [info level]; return $t}\nputs [p]\n','e':'proc p {} {puts [info frame]; return 1}\nputs a\nputs [p]\nputs b\n','f':'proc p {} {puts [uplevel 1 {info level}]; return 1}\nputs a\nputs [p]\nputs b\n'}
P={k:'proc fresh {} {return 1}\n'+t for k,t in P.items()}
gen.P=P;exec(compile(src[src.index("if __name__=='__main__':"):],'m','exec'),dict(vars(gen),__name__='__main__',P=P,one=gen.one))
